#!/usr/bin/python3
"""Offline app-server fixture. It requires a synthetic scenario file."""
import json
import os
from pathlib import Path
import signal
import sys

home = Path(os.environ["CODEX_HOME"])
assert Path.home() == home and Path.cwd() == Path("/")
assert sys.argv[1:] == ["app-server"]
assert not ({"OPENAI_API_KEY", "CODEX_API_KEY", "SYNTHETIC_BAIT"} & set(os.environ))
scenario = (home/"case").read_text()
(home/"pid").write_text(str(os.getpid()))


def read(method, num):
    request = json.loads(input())
    assert request["method"] == method and request.get("id") == num, request
    with (home/"calls").open("a") as f:
        print(method, file=f)
    return request.get("params")


def send(num, data):
    print(json.dumps({"id": num, "result": data}), flush=True)


hello = read("initialize", 1)
assert hello["clientInfo"]["title"] == "P3 Code"
print("PRIVATE", file=sys.stderr)
if scenario == "wait":
    signal.pause()
if scenario == "bad":
    print('{bad json')
    sys.exit()
if scenario == "flood":
    print("x"*1048577)
    sys.exit()
if scenario == "notify":
    for _ in range(256):
        print('{"method":"ignore"}')
    sys.exit()
print('{"method":"notification","params":"PRIVATE"}')
print('{"id":1,"method":"serverRequest","params":{}}')
if scenario == "split":
    sys.stdout.write('{"id":1,"result":{}}\n{"method":"notifi')
    sys.stdout.flush()
else:
    send(1, {})
read("initialized", None)
assert read("account/read", 2) == {"refreshToken": False}
if scenario == "split":
    print('cation"}')
    scenario = "32"
if scenario == "anon":
    send(2, {"account":None})
elif scenario == "apikey":
    send(2, {"account":{"type":"apiKey"}})
elif scenario == "missing":
    send(2, {})
else:
    send(2, {"account":{"type":"chatgpt","email":"PRIVATE"}})
    assert read("account/rateLimits/read", 3) == {}
    if scenario == "error":
        print('{"id":3,"error":{"message":"PRIVATE"}}')
    elif scenario == "invalid":
        send(3, {"rateLimits":{}})
    else:
        print('{"id":"3","result":{}}')
        send(3, {"rateLimits":{"planType":"pro","primary":{"usedPercent":int(scenario),
            "resetsAt":4102444800,"windowDurationMins":300}},
            "rateLimitResetCredits":{"availableCount":2,"credits":[
                {"status":"available","expiresAt":4102444700,"id":"PRIVATE"}]}})
