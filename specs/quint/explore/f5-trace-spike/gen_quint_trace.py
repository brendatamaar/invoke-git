"""Turn an NDJSON trace into a Quint module instantiating driver.T.

Usage: python3 -I gen_quint_trace.py <trace.ndjson> <out.qnt> <driver path>
"""
import json, sys

src, out, drv = sys.argv[1:4]
lines = [json.loads(l) for l in open(src) if l.strip()]
items = ",\n    ".join(
    "{ label: %s, phase: %s }" % (json.dumps(l["action"]), json.dumps(l.get("phase", "")))
    for l in lines)
name = "trace_" + "".join(c if c.isalnum() else "_" for c in src.rsplit("/", 1)[-1].rsplit(".", 1)[0])
open(out, "w").write(
    "module %s {\n  pure val Trace = [\n    %s\n  ]\n  import driver(T = Trace).* from \"%s\"\n\n"
    "  run replay = tInit.then(%d.reps(_ => tStep)).expect(accepted)\n}\n"
    % (name, items, drv, len(lines) - 1))
print(name, len(lines))
