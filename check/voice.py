"""Drives an nr-voice with the real models: Light says a line into a file, Parakeet hears its own sample.
usage: python -I voice.py NR_VOICE SPEECH_FOLDER OUT_FILE"""
import array, base64, json, pathlib, subprocess, sys, wave

program, speech, out = sys.argv[1:]
voice = subprocess.Popen([program, speech], stdin=subprocess.PIPE, stdout=subprocess.PIPE)


def ask(line=None):
    if line:
        voice.stdin.write((json.dumps(line) + "\n").encode())
        voice.stdin.flush()
    return json.loads(voice.stdout.readline())


assert ask() == {"ready": True}
said = ask({"id": 1, "op": "say", "text": "The build is ready."})
pcm = base64.b64decode(said["pcm"])
assert said["rate"] == 44100 and len(pcm) > 4 * 44100 // 2, "Light said no line"
pathlib.Path(out).write_bytes(pcm)
print(f"Light: {len(pcm) // 4 / 44100:.1f} s of sound")

with wave.open(str(pathlib.Path(speech) / "sherpa-onnx-nemo-parakeet-tdt-0.6b-v2-int8/test_wavs/0.wav")) as sample:
    assert (sample.getnchannels(), sample.getsampwidth(), sample.getframerate()) == (1, 2, 16000)
    ints = array.array("h", sample.readframes(sample.getnframes()))
floats = array.array("f", (x / 32768 for x in ints))
heard = ask({"id": 2, "op": "hear", "pcm": base64.b64encode(floats.tobytes()).decode()})
print("Parakeet:", heard)
assert len(heard["text"].split()) > 5
voice.stdin.close()
assert voice.wait(30) == 0
