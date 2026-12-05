#!/usr/bin/env python3
"""A random build campaign with openings, headless: each case is made with Create Case and its
openings added one by one with Add Opening; then base and cover are measured. A case fails on
any error (a raw SolidCraft error above all), a volume the reply gives that the bodies do not
have, other than two bodies, or base and cover that overlap.

The cases come from a seeded generator in the plugin's tests (src/campaign.rs):
    python3 tools/campaign.py 120 7      # 120 cases from seed 7
    python3 tools/campaign.py 120 7 catalogue   # boards of the catalogue, random headers and
                                                # add-ons the dialog offers, up to 3 openings more
"""
import concurrent.futures
import json
import os
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PLUGIN = os.path.join(ROOT, "casewright")


def approval():
    out = subprocess.run(["solidcraft-cli", "exec", "plugin.inspect", json.dumps({"path": PLUGIN})],
                         capture_output=True, text=True, check=True)
    return json.loads(out.stdout)["approval"]


def cases(n, seed, which):
    out = os.path.join(tempfile.mkdtemp(), "cases.json")
    env = dict(os.environ, CAMPAIGN_OUT=out, CAMPAIGN_N=str(n), CAMPAIGN_SEED=str(seed))
    test = "campaign::catalogue_campaign" if which == "catalogue" else "campaign::campaign"
    subprocess.run(["cargo", "test", "-q", "-p", "casewright-plugin", test, "--", "--ignored", "--exact"],
                   cwd=ROOT, env=env, check=True, capture_output=True)
    return json.load(open(out))


def check(item, approved):
    case, openings = item["case"], item["openings"]
    run = lambda entry, p: {"command": "plugin.run", "params": {
        "path": PLUGIN, "approval": approved, "entry": entry, "preview": False, "params": p}}
    script = [run("create", case)] + [run("opening", o) for o in openings]
    script += [{"command": "inspect.measure", "params": {}},
               {"command": "inspect.clearance", "params": {"bodies": ["c1 Base"], "against": ["c1 Cover"]}}]
    out = subprocess.run(["solidcraft-cli", "run", "-", "--results"], input=json.dumps(script), capture_output=True, text=True)
    try:
        results = json.loads(out.stdout)
        results = results["results"] if isinstance(results, dict) else results
        reply = results[len(openings)]["result"]
        bodies = {b["name"]: b for b in results[-2]["bodies"]}
        overlaps = results[-1]["overlaps"]
    except (ValueError, KeyError, IndexError, TypeError):
        return [f"the run failed: {(out.stdout + out.stderr)[-500:]}"]
    faults = []
    if sorted(bodies) != ["c1 Base", "c1 Cover"]:
        faults.append(f"bodies {sorted(bodies)}")
    for part in ("base", "cover"):
        said, body = reply["volume_mm3"][part], bodies.get(f"c1 {part.title()}")
        if body and abs(body["volume_mm3"] - said) > max(1e-6 * said, 0.001):
            faults.append(f"{part} measures {body['volume_mm3']:.4f}, the reply says {said:.4f}")
    if overlaps:
        faults.append(f"base and cover overlap: {json.dumps(overlaps)[:200]}")
    return faults


def main():
    n = int(sys.argv[1]) if len(sys.argv) > 1 else 100
    seed = int(sys.argv[2]) if len(sys.argv) > 2 else 1
    work = cases(n, seed, sys.argv[3] if len(sys.argv) > 3 else "")
    approved = approval()
    failed = 0
    with concurrent.futures.ThreadPoolExecutor(4) as pool:
        for item, faults in zip(work, pool.map(lambda w: check(w, approved), work)):
            if faults:
                failed += 1
                print(f"FAIL  {len(item['openings'])} openings more: {json.dumps(item)}")
                for fault in faults:
                    print(f"      {fault}")
    made = sum(len(w["openings"]) for w in work)
    print(f"campaign: {len(work)} cases, {made} openings added, {len(work) - failed} passed, {failed} failed")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
