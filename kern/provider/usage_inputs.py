#!/usr/bin/env python3
"""Write transcripts/usage: requests that check the quota reading P3 takes
from Codex's app server for a linked account (Store::refresh_codex_usage).

Usage: usage_inputs.py [DIR]

Each NAME.case holds one request with `op` usage, as account_inputs.py
writes them: `command` is the profile's command and `home` its account
folder. `account` holds the script fake/launch plays as `app-server`:
the handshake, then the answer to `account/rateLimits/read`. `unlink`
names the programs to take out of BASE/bin first. A few cases wait for
the twenty seconds, so the whole set takes about twenty-one seconds.
"""
import json
import os
import shutil
import sys

here = os.path.dirname(os.path.realpath(__file__))
out = sys.argv[1] if len(sys.argv) > 1 else os.path.join(here, "transcripts", "usage")
READ = {"do": "read"}
HANG = {"do": "hang"}
INIT = '{"id":1,"result":{"userAgent":"codex/0.0"}}'


def line(value):
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"))


def case(file, account, command="codex", **fields):
    spec = {"op": "usage", "command": command, "home": "@BASE@/home", "account": account}
    spec.update(fields)
    with open(os.path.join(out, file + ".case"), "w", encoding="utf-8") as f:
        json.dump(spec, f, ensure_ascii=False, indent=1)
        f.write("\n")


def usage(file, *steps, **fields):
    """Codex's app server: the handshake, then the steps."""
    case(file, {"app-server": [READ, INIT, READ] + list(steps)}, **fields)


def answer(file, result, **fields):
    """The result, as a value or as the text of one, read after the request."""
    text = result if isinstance(result, str) else line(result)
    usage(file, READ, '{"id":2,"result":' + text + "}", **fields)


def window(percent=42, minutes=300, resets=1800000000):
    return {"usedPercent": percent, "windowDurationMins": minutes, "resetsAt": resets}


def limits(primary=None, secondary=None, **extra):
    value = {}
    if primary is not None:
        value["primary"] = primary
    if secondary is not None:
        value["secondary"] = secondary
    value.update(extra)
    return value


def primary(text):
    """A reading whose primary window's members are written as `text`."""
    return '{"rateLimits":{"primary":{' + text + "}}}"


def shapes():
    answer("basic", {
        "rateLimits": limits(window(42, 300, 1800000000), window(7.5, 10080, 1800500000), planType="pro"),
        "rateLimitResetCredits": {"availableCount": 2, "credits": [
            {"id": "private", "status": "available", "expiresAt": 1800000000}]}})
    answer("unit_sample", {
        "rateLimits": {"primary": {"usedPercent": 42, "windowDurationMins": 300, "resetsAt": 1800000000},
                       "secondary": {"usedPercent": 112}, "planType": "pro"},
        "rateLimitResetCredits": {"availableCount": 2, "credits": [{"id": "private"}]}})
    answer("primary_only", {"rateLimits": limits(window())})
    answer("secondary_only", {"rateLimits": limits(secondary=window(3, 10080))})
    answer("bare_windows", {"rateLimits": limits({"usedPercent": 1}, {"usedPercent": 2})})
    answer("credits_only", {"rateLimits": {}, "rateLimitResetCredits": {"availableCount": 0}})
    answer("nothing", {"rateLimits": {}})
    answer("nothing_but_tier", {"rateLimits": {"planType": "pro"}})
    answer("windows_odd", {"rateLimits": {"primary": None, "secondary": [window()]}})
    answer("windows_scalar", {"rateLimits": {"primary": 5, "secondary": "x"},
                              "rateLimitResetCredits": {"availableCount": 1}})
    answer("windows_empty", {"rateLimits": limits({}, {})})
    for name, value in [("missing", None), ("null", "null"), ("list", "[]"), ("number", "1"),
                        ("string", '"x"'), ("true", "true")]:
        text = '{"other":1}' if value is None else '{"rateLimits":' + value + "}"
        answer("limits_" + name, text)
    for name, value in [("list", "[]"), ("null", "null"), ("number", "7"), ("string", '"x"'),
                        ("false", "false"), ("empty", "{}")]:
        answer("result_" + name, value)
    answer("extra_members", {"x": {"rateLimits": 5}, "rateLimits": limits(window(), extra=[1, {"primary": 1}]),
                             "z": [[[]]]})
    answer("spaces", ' { "rateLimits" : { "primary" : { "usedPercent" : 5 , "windowDurationMins" : 300 } } } ')
    answer("escaped_keys", '{"rate\\u004cimits":{"pri\\u006dary":{"used\\u0050ercent":9}}}')


def percents():
    texts = ["0", "-0", "-0.0", "0.0", "100", "100.0", "100.00000000000001", "100.0000000000001",
             "1e2", "1E2", "1e+2", "10e1", "99.99999999999999", "1e-320", "5e-324", "0.1", "33.333333333333336",
             "12.345678901234567890123", "1.7976931348623157e-300", "-1", "-0.5", "-1e-300",
             '"42"', "null", "true", "18446744073709551615", "100000000000000000000000e-22",
             "0.1e1", "0.000000000000000000000000000001", "50.000000000000001", "66.66666666666667",
             "1" + "0" * 400 + "e-399", "0." + "0" * 300 + "1e302", "2.5", "12.5", "0.3", "7",
             "0.001", "0.0001", "0.0015", "0.00099999", "0.00012345"]
    for i, text in enumerate(texts):
        answer(f"percent_{i:02}", primary('"usedPercent":' + text))
    answer("percent_both", '{"rateLimits":{"primary":{"usedPercent":0.7},"secondary":{"usedPercent":99.5}}}')


def durations():
    texts = ["300", "10080", "0", "1", "525600", "525601", "1440", "18446744073709551615",
             "18446744073709551616", "-5", "-0", "300.0", "3e2", "null", '"300"', "9223372036854775808",
             "60", "true"]
    for i, text in enumerate(texts):
        answer(f"minutes_{i:02}", primary('"usedPercent":10,"windowDurationMins":' + text))
    answer("minutes_secondary_default", '{"rateLimits":{"secondary":{"usedPercent":10,"windowDurationMins":0}}}')


def resets():
    texts = ["0", "1800000000", "-1", "-62167219200", "-62167219201", "253402300799", "253402300800",
             "-377705116800", "9223372036854775807", "-9223372036854775808", "9223372036854775808",
             "1.5e9", '"1800000000"', "null", "951782400", "1709164800", "4107542400", "-86401", "86399",
             "-62162035200", "-62135596800", "946684799", "-0", "1700000000.0", "253370764800",
             "-2208988800", "68256000", "4102444800", "-62167132801", "-62162078400", "-62162121600"]
    for i, text in enumerate(texts):
        answer(f"resets_{i:02}", primary('"usedPercent":10,"resetsAt":' + text))


def tiers():
    texts = ['"pro"', '""', '"plus_team"', '"' + "a" * 48 + '"', '"' + "a" * 49 + '"', '"pro-x"',
             '"pró"', "5", "null", '"PRO_2"', '"pro "', '"\\u0070ro"', '"a\\u0000"', "[]"]
    for i, text in enumerate(texts):
        answer(f"tier_{i:02}", '{"rateLimits":{"primary":{"usedPercent":1},"planType":' + text + "}}")
    answer("tier_alone", '{"rateLimits":{"planType":"pro"},"rateLimitResetCredits":{"availableCount":1}}')


def credits():
    counts = ["0", "3", "18446744073709551615", "18446744073709551616", "-1", "1.0", '"2"', "null", "-0"]
    for i, text in enumerate(counts):
        answer(f"count_{i:02}", '{"rateLimits":{},"rateLimitResetCredits":{"availableCount":' + text + "}}")
    for name, text in [("null", "null"), ("list", '[{"availableCount":1}]'), ("number", "1"),
                       ("string", '"x"')]:
        answer("summary_" + name, '{"rateLimits":{"primary":{"usedPercent":1}},"rateLimitResetCredits":' + text + "}")

    def expiring(file, rows, count=1):
        answer(file, {"rateLimits": {}, "rateLimitResetCredits": {"availableCount": count, "credits": rows}})

    def credit(at, status="available", **extra):
        value = {"id": "c", "status": status, "expiresAt": at}
        value.update(extra)
        return value

    expiring("expiry_min", [credit(1900000000), credit(1800000000), credit(2000000000)])
    expiring("expiry_status", [credit(1700000000, "used"), credit(1600000000, "Available"),
                               credit(1500000000, None), credit(1400000000, 5), credit(1900000000)])
    expiring("expiry_none_available", [credit(1700000000, "used")])
    expiring("expiry_empty", [])
    expiring("expiry_odd", [None, 5, "x", [], [credit(1)], {}, credit(1950000000)])
    expiring("expiry_values", [credit(1.5e9), credit("1600000000"), credit(None), credit(True),
                               {"status": "available"}, credit(1990000000)])
    expiring("expiry_negative", [credit(1900000000), credit(-1)])
    expiring("expiry_out_of_range", [credit(1900000000), credit(-9999999999999)])
    expiring("expiry_huge", [credit(1900000000), credit(9223372036854775807)])
    expiring("expiry_u64", [credit(1900000000), credit(9223372036854775808)])
    expiring("expiry_128", [credit(1900000000 + i) for i in range(127)] + [credit(1800000000)])
    expiring("expiry_129", [credit(1900000000 + i) for i in range(128)] + [credit(1800000000)])
    expiring("expiry_129_odd", [None] * 128 + [credit(1800000000)])
    expiring("expiry_without_count", [credit(1800000000)], count=None)
    answer("credits_object", '{"rateLimits":{},"rateLimitResetCredits":{"availableCount":1,"credits":{"a":1}}}')
    answer("credits_null", '{"rateLimits":{},"rateLimitResetCredits":{"availableCount":1,"credits":null}}')
    answer("expiry_without_windows_or_count",
           '{"rateLimits":{},"rateLimitResetCredits":{"credits":[{"status":"available","expiresAt":1}]}}')
    answer("expiry_nested", {"rateLimits": {}, "rateLimitResetCredits": {"availableCount": 1, "credits": [
        credit(1800000000, extra={"deep": [[[{"status": "available", "expiresAt": 1}]]]})]}})


def repeats():
    answer("repeat_limits", '{"rateLimits":{"primary":{"usedPercent":1}},"rateLimits":{"primary":{"usedPercent":2}}}')
    answer("repeat_limits_bad", '{"rateLimits":{"primary":{"usedPercent":1}},"rateLimits":5}')
    answer("repeat_primary", '{"rateLimits":{"primary":{"usedPercent":1,"windowDurationMins":300},'
                             '"primary":{"usedPercent":2}}}')
    answer("repeat_percent", '{"rateLimits":{"primary":{"usedPercent":1,"usedPercent":"x"}},'
                             '"rateLimitResetCredits":{"availableCount":1}}')
    answer("repeat_count", '{"rateLimits":{},"rateLimitResetCredits":{"availableCount":1,"availableCount":2}}')
    answer("repeat_status", '{"rateLimits":{},"rateLimitResetCredits":{"availableCount":1,"credits":['
                            '{"status":"available","expiresAt":5,"status":"used"},'
                            '{"status":"used","expiresAt":7,"status":"available"}]}}')


def flow():
    ok = line({"id": 2, "result": {"rateLimits": limits(window())}})
    usage("request_line", READ, ok)
    usage("events_first", READ, '{"method":"account/updated","params":{}}', '{"id":3,"result":{}}',
          '{"id":2,"method":"x"}', ok)
    usage("declined", READ, '{"id":2,"error":{"code":-1,"message":"no"}}')
    usage("closed", READ, {"do": "exit", "status": 0})
    usage("invalid_line", READ, "nope")
    usage("number_too_big", READ, '{"id":2,"result":{"rateLimits":{"primary":{"usedPercent":1e400}}}}')
    usage("close_slow", READ, ok, HANG)
    usage("many_events", READ, {"do": "repeat", "line": '{"method":"x"}', "count": 256}, ok)
    usage("events_255", READ, {"do": "repeat", "line": '{"method":"x"}', "count": 255}, ok)
    usage("missing_program", READ, ok, unlink=["codex"])
    usage("home_file", READ, ok, home="@BASE@/file")
    usage("home_missing", READ, ok, home="@BASE@/missing")
    case("start_closed", {"app-server": [{"do": "exit", "status": 0}]})
    case("start_declined", {"app-server": [READ, '{"id":1,"error":{}}']})
    usage("args", READ, ok, args=["--model", "x", "-c", 'model_reasoning_effort="high"'])
    # Only the twenty seconds end these. The last answers 0.2 seconds before
    # them, so they run out while the server is being closed.
    case("start_hang", {"app-server": [READ, HANG]})
    usage("request_hang", READ, HANG)
    usage("close_late", READ, {"do": "sleep", "seconds": 19.8}, ok, HANG)


def main():
    shutil.rmtree(out, ignore_errors=True)
    os.makedirs(out)
    shapes()
    percents()
    durations()
    resets()
    tiers()
    credits()
    repeats()
    flow()


if __name__ == "__main__":
    main()
