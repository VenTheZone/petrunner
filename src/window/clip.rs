use super::*;
use smithay_client_toolkit::reexports::client::{Proxy, backend::ObjectData, globals::GlobalList};
use std::io::Write;
use std::sync::Arc;
use wayland_protocols_wlr::data_control::v1::client::{
    zwlr_data_control_device_v1::{self as device, ZwlrDataControlDeviceV1},
    zwlr_data_control_manager_v1::ZwlrDataControlManagerV1,
    zwlr_data_control_offer_v1::ZwlrDataControlOfferV1,
    zwlr_data_control_source_v1::{self as source, ZwlrDataControlSourceV1},
};

const KINDS: [&str; 3] = ["text/plain;charset=utf-8", "text/plain", "UTF8_STRING"];

pub(super) struct Clip { manager: Option<ZwlrDataControlManagerV1>, device: Option<ZwlrDataControlDeviceV1> }
struct Offered(String);

impl Clip {
    pub(super) fn new(globals: &GlobalList, qh: &QueueHandle<Win>) -> Clip { Clip { manager: globals.bind(qh, 1..=1, Quiet).ok(), device: None } }
    pub(super) fn set(&mut self, qh: &QueueHandle<Win>, seats: &SeatState, text: String) -> bool {
        let (Some(manager), Some(seat)) = (&self.manager, seats.seats().next()) else { return false };
        let device = self.device.get_or_insert_with(|| manager.get_data_device(&seat, qh, Quiet));
        let source = manager.create_data_source(qh, Offered(text));
        for kind in KINDS { source.offer(kind.into()); }
        device.set_selection(Some(&source));
        true
    }
}

impl Dispatch2<ZwlrDataControlManagerV1, Win> for Quiet { fn event(&self, _: &mut Win, _: &ZwlrDataControlManagerV1, _: <ZwlrDataControlManagerV1 as Proxy>::Event, _: &Connection, _: &QueueHandle<Win>) {} }
impl Dispatch2<ZwlrDataControlOfferV1, Win> for Quiet { fn event(&self, _: &mut Win, _: &ZwlrDataControlOfferV1, _: <ZwlrDataControlOfferV1 as Proxy>::Event, _: &Connection, _: &QueueHandle<Win>) {} }
impl Dispatch2<ZwlrDataControlDeviceV1, Win> for Quiet {
    fn event(&self, win: &mut Win, _: &ZwlrDataControlDeviceV1, event: device::Event, _: &Connection, _: &QueueHandle<Win>) {
        match event {
            device::Event::Selection { id: Some(offer) } | device::Event::PrimarySelection { id: Some(offer) } => offer.destroy(),
            device::Event::Finished => if let Some(device) = win.sys.clip.device.take() { device.destroy(); },
            _ => {}
        }
    }
    fn event_created_child(_: u16, qh: &QueueHandle<Win>) -> Arc<dyn ObjectData> { qh.make_data::<ZwlrDataControlOfferV1, _>(Quiet) }
}
impl Dispatch2<ZwlrDataControlSourceV1, Win> for Offered {
    fn event(&self, _: &mut Win, proxy: &ZwlrDataControlSourceV1, event: source::Event, _: &Connection, _: &QueueHandle<Win>) {
        match event {
            source::Event::Send { fd, .. } => {
                let text = self.0.clone();
                let _ = std::thread::Builder::new().name("paste".into()).spawn(move || { let _ = std::fs::File::from(fd).write_all(text.as_bytes()); });
            }
            source::Event::Cancelled => proxy.destroy(),
            _ => {}
        }
    }
}
