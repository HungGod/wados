#!/usr/bin/python3 -I
"""The phone's identity reader (usr/libexec/wados-phone/identity), on made-up records."""
import importlib.machinery
import importlib.util
import pathlib
import struct

path = str(pathlib.Path(__file__).parent.parent / "usr/libexec/wados-phone/identity")
loader = importlib.machinery.SourceFileLoader("identity", path)
identity = importlib.util.module_from_spec(importlib.util.spec_from_loader("identity", loader))
loader.exec_module(identity)


def record(name, value, size=None):
    value = value.encode() + b"\0"
    pad = b"\0" * (-len(value) % 4)
    return struct.pack(">32sI8s", name.encode(), len(value) if size is None else size, b"") + value + pad


def tags(*parts):
    return dict(identity.records(b"".join(parts) + bytes(64)))


hw = tags(record("radio/.range", "ATT,RET"), record("x", "abcdef"), record("radio", "RET"))
assert hw == {"radio/.range": "ATT,RET", "x": "abcdef", "radio": "RET"}, hw
assert identity.radio(hw) == "RET"
assert identity.radio({**hw, "radio": "XYZ"}) is None
assert identity.radio({"radio": "RET"}) is None  # Nothing says it's allowed.
assert identity.radio({"radio": "", "radio/.range": ""}) is None

assert identity.address(tags(record("bt_mac:str", "02:00:00:aa:bb:cc"))) == "02:00:00:AA:BB:CC"
for bad in ("", "00:00:00:00:00:00", "FF:FF:FF:FF:FF:FF", "01:00:00:00:00:01", "02:00:00:aa:bb", "02:00:00:aa:bb:cc;x"):
    assert identity.address({"bt_mac:str": bad}) is None, bad

# Damaged: too long, past the end, erased, empty, cut short.
assert tags(record("radio", "RET", size=5000)) == {}
assert dict(identity.records(record("radio", "RET", size=400))) == {}
assert dict(identity.records(b"\xff" * 4096)) == {}
assert dict(identity.records(b"")) == {}
assert dict(identity.records(record("a", "b") + record("radio", "RET")[:20])) == {"a": "b"}
print("ok: identity")
