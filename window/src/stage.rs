use crate::look::*;
use gpui::{prelude::*, *};
use petrunner::{Figure, art::Art, pose::Pose, words::State};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

const AWAKE: Duration = Duration::from_secs(30);

enum Ask { Size(u32, u32, u32), Show(Figure, Option<Box<Pose>>), Wake, Seen }

pub fn straight(pixels: &mut [u8]) {
    for p in pixels.chunks_exact_mut(4) {
        let a = p[3] as u32;
        if a > 0 && a < 255 { for c in &mut p[..3] { *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8; } }
    }
}

pub fn picture(mut pixels: Vec<u8>, width: u32, height: u32) -> Option<Arc<RenderImage>> {
    straight(&mut pixels);
    let picture = image::RgbaImage::from_raw(width, height, pixels)?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(picture)])))
}

type Drawn = Result<Arc<RenderImage>, String>;

fn run(asks: mpsc::Receiver<Ask>, out: async_channel::Sender<Drawn>, mut puppet: Result<Art, String>, mut chibi: Art) {
    let (mut figure, mut posed, mut size) = (Figure::Puppet, None::<Box<Pose>>, (0, 0, 1));
    let (mut stirred, mut drawn, mut seen, mut fresh) = (Instant::now(), Instant::now(), true, true);
    loop {
        let art = match figure { Figure::Chibi => Ok(&mut chibi), Figure::Puppet => puppet.as_mut().map_err(|why| why.clone()) };
        let wait = match &art {
            _ if !seen || size.0 == 0 => None,
            Ok(_) | Err(_) if fresh => Some(Duration::ZERO),
            Ok(art) => art.due(drawn.elapsed(), stirred.elapsed() < AWAKE),
            Err(_) => None,
        };
        let ask = match wait { Some(wait) => asks.recv_timeout(wait), None => asks.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected) };
        match ask {
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
            Ok(Ask::Size(w, h, scale)) => { (size, stirred, fresh) = ((w, h, scale), Instant::now(), true); }
            Ok(Ask::Wake) => stirred = Instant::now(),
            Ok(Ask::Seen) => seen = true,
            Ok(Ask::Show(to, pose)) => {
                if let Ok(art) = puppet.as_mut() {
                    match &pose { Some(pose) => art.hold(pose), None => if posed.is_some() { art.show(State::Idle) } }
                }
                (figure, posed, stirred, fresh) = (to, pose, Instant::now(), true);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                let since = drawn.elapsed();
                drawn = Instant::now();
                let picture = art.and_then(|art| art.draw((size.0, size.1), size.2, since, stirred.elapsed() < AWAKE)).and_then(|pixels| picture(pixels, size.0, size.1).ok_or_else(|| "a picture of a wrong size".into()));
                fresh = false;
                seen = picture.is_err();
                if out.send_blocking(picture).is_err() { return; }
            }
        }
    }
}

pub struct Stage { asks: mpsc::Sender<Ask>, picture: Option<Arc<RenderImage>>, trouble: Option<SharedString>, size: (u32, u32, u32), shown: (Figure, Option<Box<Pose>>), new: bool, _pictures: Task<()> }

impl Stage {
    pub fn new(calm: bool, window: &mut Window, cx: &mut Context<Self>) -> Stage {
        let (puppet, chibi) = (Art::new(Figure::Puppet, calm), Art::new(Figure::Chibi, calm).expect("whole pictures need no graphics device"));
        let ((asks, asked), (out, pictures)) = (mpsc::channel(), async_channel::bounded::<Drawn>(1));
        let trouble = std::thread::Builder::new().name("her".into()).spawn(move || run(asked, out, puppet, chibi)).err().map(|e| format!("She cannot be drawn: {e}").into());
        let _pictures = cx.spawn_in(window, async move |stage, cx| {
            while let Ok(next) = pictures.recv().await {
                let gone = stage.update_in(cx, |stage, window, cx| {
                    let old = match next {
                        Ok(picture) => { (stage.new, stage.trouble) = (true, None); stage.picture.replace(picture) }
                        Err(why) => { stage.trouble = Some(format!("She cannot be drawn: {why}").into()); stage.picture.take() }
                    };
                    if let Some(old) = old { cx.drop_image(old, Some(window)); }
                    cx.notify();
                }).is_err();
                if gone { return; }
            }
        });
        Stage { asks, picture: None, trouble, size: (0, 0, 1), shown: (Figure::Puppet, None), new: false, _pictures }
    }
    pub fn show(&mut self, figure: Figure, pose: Option<&Pose>) {
        if (self.shown.0, self.shown.1.as_deref()) == (figure, pose) { return; }
        self.shown = (figure, pose.cloned().map(Box::new));
        let _ = self.asks.send(Ask::Show(figure, self.shown.1.clone()));
    }
    pub fn wake(&self) { let _ = self.asks.send(Ask::Wake); }
}

fn fit(b: Bounds<Pixels>, picture: Size<f32>) -> Bounds<Pixels> {
    let k = (b.size.width.as_f32() / picture.width.max(1.)).min(b.size.height.as_f32() / picture.height.max(1.));
    let whole = gpui::size(px(picture.width * k), px(picture.height * k));
    if (whole.width - b.size.width).abs() < px(1.) && (whole.height - b.size.height).abs() < px(1.) { return b; }
    Bounds::new(point(b.left() + (b.size.width - whole.width) / 2., b.bottom() - whole.height), whole)
}

impl Render for Stage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (picture, stage, painted) = (self.picture.clone(), cx.weak_entity(), cx.weak_entity());
        div().id("preview").size_full().relative().overflow_hidden().role(Role::Image).aria_label("Preview of her")
            .on_hover(cx.listener(|stage, over: &bool, _, _| if *over { stage.wake() }))
            .child(canvas(move |b, window, cx| {
                let dots = window.scale_factor();
                let size = ((b.size.width.as_f32() * dots).round() as u32, (b.size.height.as_f32() * dots).round() as u32, dots.round().max(1.) as u32);
                let _ = stage.update(cx, |stage, _| if stage.size != size { stage.size = size; let _ = stage.asks.send(Ask::Size(size.0, size.1, size.2)); });
            }, move |b, _, window, cx| if let Some(picture) = picture {
                let at = fit(b, picture.size(0).map(|v| i32::from(v) as f32));
                let _ = window.paint_image(at, at, Corners::default(), picture, 0, false);
                let _ = painted.update(cx, |stage, _| if std::mem::take(&mut stage.new) { let _ = stage.asks.send(Ask::Seen); });
            }).absolute().inset_0())
            .children(self.trouble.clone().map(|why| div().absolute().inset_0().flex().items_center().justify_center().p_4().text_size(px(SMALL)).text_color(ink(PINK)).child(why)))
    }
}

#[cfg(test)]
mod tests {
    use super::straight;
    #[test]
    fn colours_come_back_from_being_premultiplied() {
        let mut pixels = vec![100, 50, 25, 128, 7, 7, 7, 255, 0, 0, 0, 0, 200, 0, 0, 100];
        straight(&mut pixels);
        assert_eq!(pixels, [199, 100, 50, 128, 7, 7, 7, 255, 0, 0, 0, 0, 255, 0, 0, 100]);
    }
}
