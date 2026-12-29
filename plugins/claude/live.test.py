#!/usr/bin/env python3
import fcntl, json, os, pty, re, shutil, signal, struct, subprocess, sys, tempfile, termios, threading, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PLUGIN = os.path.dirname(os.path.abspath(__file__))
CLAUDE = shutil.which("claude") or sys.exit("claude is not in PATH")
KEY = "sk-ant-api03-" + "0" * 40
asked = []


def use(name, given):
    return {"type": "tool_use", "id": "toolu_%d" % time.monotonic_ns(), "name": name, "input": given}


def say(text):
    return {"type": "text", "text": text}


def script(name, folder, seen):
    bash = lambda command: use("Bash", {"command": command, "description": "x"})
    question = {"question": "Which one?", "header": "Pick", "multiSelect": False,
                "options": [{"label": "A", "description": "a"}, {"label": "B", "description": "b"}]}
    return {
        "refuse": lambda: [bash("touch refused")],
        "refusetext": lambda: [say("I will run it."), bash("touch refused")],
        "parallel": lambda: [use("Read", {"file_path": folder + "/a.txt"}), bash("sleep 3")],
        "slow": lambda: [bash("sleep 6")],
        "question": lambda: [use("AskUserQuestion", {"questions": [question]})],
        "plan": lambda: [use("Write", {"file_path": re.findall(r"create your plan at (\S+?\.md)", seen)[-1], "content": "- one step\n"})],
    }[name]()


class Model(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def answer(self, body, kind="application/json"):
        self.send_response(200)
        self.send_header("content-type", kind)
        self.send_header("content-length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_POST(self):
        given = json.loads(self.rfile.read(int(self.headers["content-length"])))
        if "count_tokens" in self.path:
            return self.answer(b'{"input_tokens":1}')
        blocks = [say("ok")]
        if given.get("tools"):
            asked.append(json.dumps(given["messages"]))
            last = []
            for message in reversed(given["messages"]):
                if message["role"] == "assistant":
                    break
                content = message["content"]
                last = ([say(content)] if isinstance(content, str) else content) + last
            marks = [b["text"].split("SCRIPT:")[1].split()[0] for b in last if b["type"] == "text" and "SCRIPT:" in b["text"]]
            if not any(b["type"] == "tool_result" for b in last):
                if marks:
                    blocks = script(marks[-1], self.server.folder, asked[-1])
            elif [b.get("name") for m in given["messages"] if m["role"] == "assistant" for b in m["content"]][-1] == "Write":
                blocks = [use("ExitPlanMode", {})]
        stop = "tool_use" if blocks[-1]["type"] == "tool_use" else "end_turn"
        message = {"id": "msg_%d" % time.monotonic_ns(), "type": "message", "role": "assistant", "model": given["model"],
                   "content": blocks, "stop_reason": stop, "stop_sequence": None, "usage": {"input_tokens": 1, "output_tokens": 1}}
        if not given.get("stream"):
            return self.answer(json.dumps(message).encode())
        out = [("message_start", {"message": dict(message, content=[], stop_reason=None)})]
        for i, block in enumerate(blocks):
            if block["type"] == "text":
                empty, delta = say(""), {"type": "text_delta", "text": block["text"]}
            else:
                empty, delta = dict(block, input={}), {"type": "input_json_delta", "partial_json": json.dumps(block["input"])}
            out += [("content_block_start", {"index": i, "content_block": empty}),
                    ("content_block_delta", {"index": i, "delta": delta}), ("content_block_stop", {"index": i})]
        out += [("message_delta", {"delta": {"stop_reason": stop, "stop_sequence": None}, "usage": {"output_tokens": 1}}),
                ("message_stop", {})]
        self.answer("".join("event: %s\ndata: %s\n\n" % (t, json.dumps(dict(d, type=t))) for t, d in out).encode(), "text/event-stream")


def write(path, text, mode=0o644):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        f.write(text)
    os.chmod(path, mode)


class Session:
    def __init__(self, top, port, *words):
        self.home, self.folder = tempfile.mkdtemp(dir=top), tempfile.mkdtemp(dir=top)
        self.sent, self.hers = self.home + "/sent", self.home + "/hers"
        write(self.sent, "")
        write(self.hers, "")
        write(self.folder + "/a.txt", "a\n")
        subprocess.run(["git", "init", "-q", self.folder], check=True, env={"PATH": os.environ["PATH"], "HOME": self.home})
        write(self.home + "/.claude.json", json.dumps({
            "hasCompletedOnboarding": True, "theme": "dark", "customApiKeyResponses": {"approved": [KEY[-20:]]},
            "projects": {os.path.realpath(self.folder): {
                "hasTrustDialogAccepted": True, "hasClaudeMdExternalIncludesWarningShown": True,
                "hasClaudeMdExternalIncludesApproved": False}}}))
        write(self.home + "/.claude/settings.json", json.dumps({"permissions": {"allow": ["Bash(sleep:*)"]}}))
        write(self.home + "/.local/share/petrunner/local/petrunner",
              "#!/bin/sh\n[ \"$1\" = link ] || exit 0\necho '{\"t\":\"want\",\"state\":true,\"text\":true}'\n"
              "tail -n +1 -f %s &\ncat >>%s\nkill $!\n" % (self.hers, self.sent), 0o755)
        env = {"HOME": self.home, "PATH": os.environ["PATH"], "TERM": "xterm-256color", "LANG": "C.UTF-8",
               "TMPDIR": top, "CLAUDE_CODE_TMPDIR": top, "ANTHROPIC_API_KEY": KEY,
               "ANTHROPIC_BASE_URL": "http://127.0.0.1:%d" % port, "DISABLE_AUTOUPDATER": "1",
               "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1"}
        self.pid, self.tty = pty.fork()
        if self.pid == 0:
            os.chdir(self.folder)
            os.execve(CLAUDE, [CLAUDE, "--plugin-dir", plugin, "--model", "haiku", "--permission-mode", "default", *words], env)
        fcntl.ioctl(self.tty, termios.TIOCSWINSZ, struct.pack("HHHH", 50, 160, 0, 0))
        self.screen = bytearray()
        threading.Thread(target=self.drain, daemon=True).start()

    def start(self):
        self.until("open", lambda: self.lines("open"))
        time.sleep(2)

    def drain(self):
        try:
            while chunk := os.read(self.tty, 4096):
                self.screen += chunk
        except OSError:
            pass

    def lines(self, kind):
        with open(self.sent) as f:
            return [line for line in map(json.loads, f.read().split("\n")[:-1]) if line["t"] == kind]

    def states(self):
        return [line["e"] for line in self.lines("state")]

    def until(self, what, test, seconds=30):
        end = time.monotonic() + seconds
        while not test():
            if time.monotonic() > end:
                raise AssertionError("waited for %s; got %s" % (what, self.states()))
            time.sleep(0.1)

    def key(self, keys):
        os.write(self.tty, keys.encode())

    def type(self, text):
        self.key(text)
        time.sleep(0.5)
        self.key("\r")

    def turn(self, name):
        before = len(self.states())
        self.type("SCRIPT:" + name)
        self.until(name, lambda: len(self.states()) > before)
        return lambda: self.states()[before:]

    def prompt(self, number, text):
        with open(self.hers, "a") as f:
            f.write(json.dumps({"t": "prompt", "s": self.lines("open")[-1]["s"], "id": number, "text": text}) + "\n")
        self.until("took", lambda: any(line["id"] == number for line in self.lines("took")))
        return [line["how"] for line in self.lines("took") if line["id"] == number][0]

    def close(self):
        os.killpg(self.pid, signal.SIGKILL)
        os.waitpid(self.pid, 0)


def refused(s, name):
    states = s.turn(name)
    s.until("wait", lambda: "wait" in states())
    time.sleep(1)
    s.key("\x1b")
    s.until("the end", lambda: states()[-1] in ("idle", "done", "failed"))
    time.sleep(1)
    assert "done" not in states() and states()[-1] == "idle", states()
    assert not s.lines("text"), s.lines("text")


def waits_and_takes_no_prompt(s, name, number):
    states = s.turn(name)
    s.until("wait", lambda: states()[-1] == "wait")
    time.sleep(1)
    how = s.prompt(number, "yes")
    assert how == "no" and states()[-1] == "wait", (how, states())
    s.key("\x1b")
    s.until("the end of the wait", lambda: states()[-1] != "wait")


def refusal(s):
    refused(s, "refuse")


def refusal_after_words(s):
    refused(s, "refusetext")


def question(s):
    waits_and_takes_no_prompt(s, "question", 1)


def plan(s):
    waits_and_takes_no_prompt(s, "plan", 2)


def tools_side_by_side(s):
    states = s.turn("parallel")
    s.until("done", lambda: states()[-1:] == ["done"])
    assert states() == ["think", "read", "run", "run", "think", "done"], states()


def steering(s):
    states = s.turn("slow")
    s.until("run", lambda: states()[-1] == "run")
    time.sleep(1)
    before = len(asked)
    how = s.prompt(3, "and also the docs")
    assert how == "steered", how
    s.until("done", lambda: states()[-1:] == ["done"])
    assert len(asked) > before and "and also the docs" in asked[before], "it did not go into the running turn"
    assert states().count("done") == 1, states()


TESTS = [(refusal, []), (refusal_after_words, []), (question, []), (plan, ["--permission-mode", "plan"]),
         (tools_side_by_side, []), (steering, [])]

top = tempfile.mkdtemp(prefix="pr-live.")
plugin = os.environ.get("PLUGIN") or shutil.copytree(PLUGIN, top + "/plugin")
server = ThreadingHTTPServer(("127.0.0.1", 0), Model)
threading.Thread(target=server.serve_forever, daemon=True).start()
failed = 0
for test, words in TESTS:
    if sys.argv[1:] and test.__name__ not in sys.argv[1:]:
        continue
    session = None
    try:
        del asked[:]
        session = Session(top, server.server_address[1], *words)
        server.folder = session.folder
        session.start()
        test(session)
        print("ok  ", test.__name__, session.states(), flush=True)
    except Exception as e:
        failed = 1
        print("FAIL", test.__name__, e, flush=True)
    finally:
        if session:
            session.close()
server.shutdown()
time.sleep(0.5)
shutil.rmtree(top, ignore_errors=True)
sys.exit(failed)
