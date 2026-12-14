"""Loopback model profile for the opt-in organizer batch test."""
from http.client import HTTPConnection
import json
import sys


def request(path, data=None):
    conn = HTTPConnection("127.0.0.1", 8082, timeout=150)
    try:
        conn.request("GET" if data is None else "POST", "/v1/" + path,
                     None if data is None else json.dumps(data).encode(),
                     {"Content-Type": "application/json"})
        response = conn.getresponse()
        if response.status != 200:
            raise RuntimeError(f"Local endpoint returned {response.status}")
        return json.loads(response.read(1048576))
    finally:
        conn.close()


prompt = sys.stdin.read()
model = request("models")["data"][0]["id"]
result = request("chat/completions", {
    "model": model, "temperature": 0, "max_tokens": 3600, "stream": False,
    "chat_template_kwargs": {"enable_thinking": False},
    "response_format": {"type": "json_object"},
    "messages": [{"role": "user", "content": prompt}],
})
with open(sys.argv[1], "a", encoding="utf-8") as log:
    print(len(json.loads(prompt.splitlines()[-1])["threads"]), file=log)
print(result["choices"][0]["message"]["content"])
