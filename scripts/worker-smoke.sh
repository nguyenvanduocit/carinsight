#!/usr/bin/env bash
# Exercise every Worker route.
#
#   scripts/worker-smoke.sh local
#       Builds the Worker, runs it with `wrangler dev --local` on throwaway state (a temp dir) and throwaway tokens,
#       runs every check, then stops it. Touches neither Cloudflare nor the real data.
#   scripts/worker-smoke.sh <base_url> <upload_token> <read_token> <app_token> <profile_token>
#       Runs the checks against a running Worker. It writes trip 20260101_120000 for the Ranger and a test VIN, a
#       test profile and a grant: point it at a scratch deployment, never at the real one.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD

if [[ "${1:-}" == "local" ]]; then
  WORK=$(mktemp -d)
  PORT=${PORT:-8799}
  printf 'LEGACY_VIN=DEM00000000000000\nUPLOAD_TOKEN=up-local\nREAD_TOKEN=rd-local\nAPP_TOKEN=app-local\nPROFILE_TOKEN=prof-local\nMCP_URL_SECRET=mcp-local\n' >"$WORK/dev.env"
  (cd crates/car-worker && worker-build --release >"$WORK/build.log" 2>&1) || { cat "$WORK/build.log"; exit 1; }
  (cd crates/car-worker && exec wrangler dev --local --port "$PORT" --persist-to "$WORK/state" \
      --env-file "$WORK/dev.env" --show-interactive-dev-session=false --log-level warn >"$WORK/wrangler.log" 2>&1) &
  WRANGLER=$!
  trap 'kill $WRANGLER 2>/dev/null || true; wait $WRANGLER 2>/dev/null || true; rm -rf "$WORK"' EXIT
  for _ in $(seq 1 60); do curl -s -o /dev/null "http://127.0.0.1:$PORT/" && break; sleep 1; done
  "$ROOT/scripts/worker-smoke.sh" "http://127.0.0.1:$PORT" up-local rd-local app-local prof-local
  exit
fi

B=$1 UP=$2 RD=$3 APP=$4 PROF=$5
RANGER=DEM00000000000000
OTHER=1HGCM82633A004352
ID=20260101_120000
CSV=crates/car-core/testdata/trip.csv
SUM=crates/car-core/testdata/summary.json
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
code() { curl -s -o /dev/null -w '%{http_code}' "$@"; }
body() { curl -s "$@"; }
check() { if [[ "$2" == "$3" ]]; then echo "ok   $1"; else echo "FAIL $1: got $2, want $3"; exit 1; fi; }
py() { python3 -I -c "$1" "${@:2}"; }

echo "== legacy Ranger paths (unchanged)"
check "no token -> 401"            "$(code "$B/v1/trips")" 401
check "read token cannot PUT"      "$(code -X PUT -H "Authorization: Bearer $RD" --data-binary @"$CSV" "$B/v1/trips/$ID.csv")" 401
check "upload token cannot GET"    "$(code -H "Authorization: Bearer $UP" "$B/v1/trips")" 401
check "summary before CSV"         "$(code -X PUT -H "Authorization: Bearer $UP" --data-binary @"$SUM" "$B/v1/trips/$ID/summary")" 200
for i in 1 2; do
  check "PUT CSV ($i)"             "$(code -X PUT -H "Authorization: Bearer $UP" --data-binary @"$CSV" "$B/v1/trips/$ID.csv")" 200
  check "PUT summary ($i)"         "$(code -X PUT -H "Authorization: Bearer $UP" --data-binary @"$SUM" "$B/v1/trips/$ID/summary")" 200
done
curl -sf -H "Authorization: Bearer $RD" "$B/v1/trips/$ID.csv" -o "$T/r.csv"
cmp -s "$T/r.csv" "$CSV" && echo "ok   CSV byte for byte" || { echo "FAIL CSV differs"; exit 1; }
n=$(body -H "Authorization: Bearer $RD" "$B/v1/trips" | py 'import json,sys; print(sum(1 for t in json.load(sys.stdin) if t["trip_id"]=="'$ID'"))')
check "trip listed once"           "$n" 1
check "legacy summary for another vin -> 400" \
  "$(py 'import json,sys; d=json.load(open(sys.argv[1])); d["vin"]=sys.argv[2]; print(json.dumps(d))' "$SUM" "$OTHER" | code -X PUT -H "Authorization: Bearer $UP" --data-binary @- "$B/v1/trips/$ID/summary")" 400
row='{"time":"12/19/2026 10:13:06.5050 AM","values":[96,105,1571]}'
curl -sf -X POST -H "Authorization: Bearer $UP" -d "{\"trip_id\":\"$ID\",\"seq\":0,\"rows\":[$row,$row,$row]}" "$B/v1/live" >/dev/null
curl -sf -X POST -H "Authorization: Bearer $UP" -d "{\"trip_id\":\"$ID\",\"seq\":1,\"rows\":[$row,$row,$row]}" "$B/v1/live" >/dev/null
n=$(body -H "Authorization: Bearer $RD" "$B/v1/live" | py 'import json,sys; d=json.load(sys.stdin); print(len([r for r in d["rows"] if r["trip_id"]=="'$ID'"]), len(d["columns"]))')
check "live dedups overlap (0..3), 41 Ranger columns" "$n" "4 41"

echo "== tokens stay in their lane"
check "upload token cannot write /v1/cars"  "$(code -X PUT -H "Authorization: Bearer $UP" --data-binary @"$CSV" "$B/v1/cars/$RANGER/trips/$ID.csv")" 401
check "app token cannot read trips"         "$(code -H "Authorization: Bearer $APP" "$B/v1/cars/$RANGER/trips")" 401
check "app token cannot read legacy trips"  "$(code -H "Authorization: Bearer $APP" "$B/v1/trips")" 401
check "app token cannot publish profiles"   "$(code -X POST -H "Authorization: Bearer $APP" -d '{}' "$B/v1/profiles")" 401
check "app token cannot change grants"      "$(code -X PUT -H "Authorization: Bearer $APP" "$B/v1/grants/$OTHER")" 401
check "profile token cannot read trips"     "$(code -H "Authorization: Bearer $PROF" "$B/v1/cars/$RANGER/trips")" 401
check "read token cannot write /v1/cars"    "$(code -X PUT -H "Authorization: Bearer $RD" --data-binary @"$CSV" "$B/v1/cars/$RANGER/trips/$ID.csv")" 401
check "read token cannot read profiles"     "$(code -H "Authorization: Bearer $RD" "$B/v1/profiles/match?vin=$RANGER")" 401
check "bad vin in path -> 404"              "$(code -H "Authorization: Bearer $RD" "$B/v1/cars/DEM0000000000000O/trips")" 404

echo "== grants"
check "Ranger granted by default"   "$(body -H "Authorization: Bearer $PROF" "$B/v1/grants" | py 'import json,sys; print(json.load(sys.stdin)["app"])')" "['$RANGER']"
check "grant probe, ungranted -> 403" "$(code -H "Authorization: Bearer $APP" "$B/v1/cars/$OTHER/grant")" 403
check "grant probe needs app token" "$(code -H "Authorization: Bearer $RD" "$B/v1/cars/$OTHER/grant")" 401
check "ungranted vin -> 403"        "$(code -X PUT -H "Authorization: Bearer $APP" --data-binary @"$CSV" "$B/v1/cars/$OTHER/trips/$ID.csv")" 403
check "grant vin"                   "$(code -X PUT -H "Authorization: Bearer $PROF" "$B/v1/grants/$OTHER")" 200
check "grant probe, granted -> 200 without history" "$(body -H "Authorization: Bearer $APP" "$B/v1/cars/$OTHER/grant" | py 'import json,sys; print(sorted(json.load(sys.stdin).items()))')" "[('granted', True), ('vin', '$OTHER')]"

echo "== two cars, same trip id"
{ cat "$CSV"; echo "other car"; } >"$T/other.csv"
py 'import json,sys; d=json.load(open(sys.argv[1])); d["vin"]=sys.argv[2]; d["profile"]="smoke@1"; d["rows"]=1; print(json.dumps(d))' "$SUM" "$OTHER" >"$T/other-sum.json"
py 'import json,sys; d=json.load(open(sys.argv[1])); d["vin"]=sys.argv[2]; print(json.dumps(d))' "$SUM" "$RANGER" >"$T/ranger-sum.json"
check "app PUT Ranger CSV"          "$(code -X PUT -H "Authorization: Bearer $APP" --data-binary @"$CSV" "$B/v1/cars/$RANGER/trips/$ID.csv")" 200
check "app PUT Ranger summary"      "$(code -X PUT -H "Authorization: Bearer $APP" --data-binary @"$T/ranger-sum.json" "$B/v1/cars/$RANGER/trips/$ID/summary")" 200
check "app PUT other CSV"           "$(code -X PUT -H "Authorization: Bearer $APP" --data-binary @"$T/other.csv" "$B/v1/cars/$OTHER/trips/$ID.csv")" 200
check "app PUT other summary"       "$(code -X PUT -H "Authorization: Bearer $APP" --data-binary @"$T/other-sum.json" "$B/v1/cars/$OTHER/trips/$ID/summary")" 200
check "summary vin != path -> 400"  "$(code -X PUT -H "Authorization: Bearer $APP" --data-binary @"$T/ranger-sum.json" "$B/v1/cars/$OTHER/trips/$ID/summary")" 400
check "other summary without profile -> 400" \
  "$(py 'import json,sys; d=json.load(open(sys.argv[1])); d.pop("profile"); print(json.dumps(d))' "$T/other-sum.json" | code -X PUT -H "Authorization: Bearer $APP" --data-binary @- "$B/v1/cars/$OTHER/trips/$ID/summary")" 400
curl -sf -H "Authorization: Bearer $RD" "$B/v1/cars/$OTHER/trips/$ID.csv" -o "$T/o.csv"
cmp -s "$T/o.csv" "$T/other.csv" && echo "ok   other CSV is its own" || { echo "FAIL other CSV"; exit 1; }
curl -sf -H "Authorization: Bearer $RD" "$B/v1/trips/$ID.csv" -o "$T/r2.csv"
cmp -s "$T/r2.csv" "$CSV" && echo "ok   Ranger CSV untouched by the other car" || { echo "FAIL Ranger CSV changed"; exit 1; }
check "other summary keeps vin, profile" \
  "$(body -H "Authorization: Bearer $RD" "$B/v1/cars/$OTHER/trips/$ID/summary" | py 'import json,sys; d=json.load(sys.stdin); print(d["vin"], d["profile"], d["rows"])')" "$OTHER smoke@1 1"
check "Ranger summary not the other's" \
  "$(body -H "Authorization: Bearer $RD" "$B/v1/trips/$ID/summary" | py 'import json,sys; print(json.load(sys.stdin)["rows"])')" \
  "$(py 'import json,sys; print(json.load(open(sys.argv[1]))["rows"])' "$SUM")"
check "/v1/cars/<Ranger> = legacy" \
  "$(body -H "Authorization: Bearer $RD" "$B/v1/cars/$RANGER/trips" | py 'import json,sys; print([t["trip_id"] for t in json.load(sys.stdin)])')" \
  "$(body -H "Authorization: Bearer $RD" "$B/v1/trips" | py 'import json,sys; print([t["trip_id"] for t in json.load(sys.stdin)])')"
check "cars listed" "$(body -H "Authorization: Bearer $RD" "$B/v1/cars" | py 'import json,sys; print(sorted(c["vin"] for c in json.load(sys.stdin)))')" "['$OTHER', '$RANGER']"

echo "== live with a profile's columns"
live() { curl -s -o /dev/null -w '%{http_code}' -X POST -H "Authorization: Bearer $APP" -d "$1" "$B/v1/cars/$OTHER/live"; }
row2='{"time":"12/19/2026 10:13:06.5050 AM","values":[800,12]}'
check "live with columns"           "$(live "{\"vin\":\"$OTHER\",\"profile\":\"smoke@1\",\"columns\":[\"RPM\",\"Speed\"],\"trip_id\":\"$ID\",\"seq\":0,\"rows\":[$row2,$row2]}")" 200
check "live vin != path -> 400"     "$(live "{\"vin\":\"$RANGER\",\"columns\":[\"RPM\"],\"trip_id\":\"$ID\",\"seq\":2,\"rows\":[$row2]}")" 400
check "live columns are the profile's" \
  "$(body -H "Authorization: Bearer $RD" "$B/v1/cars/$OTHER/live" | py 'import json,sys; d=json.load(sys.stdin); print(d["columns"], d["profile"], len(d["rows"]))')" "['RPM', 'Speed'] smoke@1 2"
live "{\"vin\":\"$OTHER\",\"profile\":\"smoke@2\",\"columns\":[\"RPM\",\"Speed\",\"Gear\"],\"trip_id\":\"$ID\",\"seq\":2,\"rows\":[$row2]}" >/dev/null
check "new columns reset the window" \
  "$(body -H "Authorization: Bearer $RD" "$B/v1/cars/$OTHER/live" | py 'import json,sys; d=json.load(sys.stdin); print(len(d["columns"]), len(d["rows"]))')" "3 1"
check "Ranger live untouched" \
  "$(body -H "Authorization: Bearer $RD" "$B/v1/live" | py 'import json,sys; d=json.load(sys.stdin); print(len(d["columns"]), len(d["rows"]))')" "41 4"

echo "== profiles"
REF=references/Ford-Ranger/signalsets/v3/default.json
if [[ -f "$REF" ]]; then
  python3 -I scripts/obdb-to-profile.py "$REF" --vin "$OTHER" --output "$T/p.json" --report "$T/report.json" >/dev/null
else
  # The OBDb checkout is optional. A clean clone has the compact Ranger profile.
  py 'import json,sys; d=json.load(open(sys.argv[1])); d.update(id="obdb-fixture", match={"vins":[sys.argv[2]]});print(json.dumps(d))' profiles/starter.json "$OTHER" >"$T/p.json"
fi
PID=$(py 'import json,sys; print(json.load(open(sys.argv[1]))["id"])' "$T/p.json")
check "no profile yet -> 404"       "$(code -H "Authorization: Bearer $APP" "$B/v1/profiles/match?vin=$OTHER")" 404
check "invalid profile -> 422"      "$(code -X POST -H "Authorization: Bearer $PROF" -d '{"schema":1}' "$B/v1/profiles")" 422
for pre in bootstrap- generic- Generic-; do
  check "reserved id $pre* -> 422" "$(py 'import json,sys; d=json.load(open(sys.argv[1])); d["id"]=sys.argv[2]+"x"; print(json.dumps(d))' "$T/p.json" "$pre" | code -X POST -H "Authorization: Bearer $PROF" --data-binary @- "$B/v1/profiles")" 422
done
check "publish -> 201 v1"           "$(curl -s -X POST -H "Authorization: Bearer $PROF" --data-binary @"$T/p.json" "$B/v1/profiles" | py 'import json,sys; d=json.load(sys.stdin); print(d["version"])')" 1
check "publish again -> v2"         "$(curl -s -X POST -H "Authorization: Bearer $PROF" --data-binary @"$T/p.json" "$B/v1/profiles" | py 'import json,sys; d=json.load(sys.stdin); print(d["version"])')" 2
curl -s -D "$T/h" -H "Authorization: Bearer $APP" "$B/v1/profiles/match?vin=$OTHER" -o "$T/m.json"
check "match returns the profile, latest version" "$(py 'import json,sys; d=json.load(open(sys.argv[1])); print(d["id"], d["version"])' "$T/m.json")" "$PID 2"
check "served profile = published JSON" "$(py 'import json,sys; a=json.load(open(sys.argv[1])); b=json.load(open(sys.argv[2])); a["version"]=b["version"]; print(a==b)' "$T/p.json" "$T/m.json")" True
py 'import json,sys; d=json.load(open(sys.argv[1])); d["id"]="smoke-big"; d["match"]={"vins":["1FTFW1E50PFA00002"],"hint_wmi":["1HG"]}; d.setdefault("attribution",{})["note"]="xé🚗"*22000; print(json.dumps(d, ensure_ascii=False, separators=(",",":")))' "$T/p.json" >"$T/big.json"
check "big profile is 128..256 KiB of UTF-8" "$(py 'import sys; n=len(open(sys.argv[1],"rb").read()); print(131072 < n <= 262144)' "$T/big.json")" True
check "publish large UTF-8 profile"     "$(code -X POST -H "Authorization: Bearer $PROF" --data-binary @"$T/big.json" "$B/v1/profiles")" 201
body -H "Authorization: Bearer $APP" "$B/v1/profiles/smoke-big/1" -o "$T/big-served.json"
check "large UTF-8 profile served whole (chunks rejoined)" "$(py 'import json,sys; a=json.load(open(sys.argv[1])); b=json.load(open(sys.argv[2])); a["version"]=1; print(a==b, len(open(sys.argv[2],"rb").read())>2*65536)' "$T/big.json" "$T/big-served.json")" "True True"
py 'import json,sys; d=json.load(open(sys.argv[1])); d.setdefault("attribution",{})["note"]="x"*300000; print(json.dumps(d, ensure_ascii=False, separators=(",",":")))' "$T/big.json" >"$T/huge.json"
check "profile over 256 KiB -> 422"  "$(code -X POST -H "Authorization: Bearer $PROF" --data-binary @"$T/huge.json" "$B/v1/profiles")" 422
ETAG=$(tr -d '\r' <"$T/h" | awk -F': ' 'tolower($1)=="etag"{print $2}')
check "match ETag"                  "$ETAG" "\"$PID@2\""
check "If-None-Match -> 304"        "$(code -H "Authorization: Bearer $APP" -H "If-None-Match: $ETAG" "$B/v1/profiles/match?vin=$OTHER")" 304
check "stale If-None-Match -> 200"  "$(code -H "Authorization: Bearer $APP" -H "If-None-Match: \"$PID@1\"" "$B/v1/profiles/match?vin=$OTHER")" 200
check "v1 kept, immutable"          "$(body -H "Authorization: Bearer $APP" "$B/v1/profiles/$PID/1" | py 'import json,sys; print(json.load(sys.stdin)["version"])')" 1
check "unknown version -> 404"      "$(code -H "Authorization: Bearer $APP" "$B/v1/profiles/$PID/9")" 404
py 'import json,sys; d=json.load(open(sys.argv[1])); d["id"]="smoke-other"; print(json.dumps(d))' "$T/p.json" >"$T/p2.json"
check "another id claiming the vin -> 409" "$(code -X POST -H "Authorization: Bearer $PROF" --data-binary @"$T/p2.json" "$B/v1/profiles")" 409
check "match unchanged after 409"   "$(body -H "Authorization: Bearer $APP" "$B/v1/profiles/match?vin=$OTHER" | py 'import json,sys; print(json.load(sys.stdin)["id"])')" "$PID"
check "reassign -> 201"             "$(code -X POST -H "Authorization: Bearer $PROF" --data-binary @"$T/p2.json" "$B/v1/profiles?reassign=1")" 201
check "match follows the reassign"  "$(body -H "Authorization: Bearer $APP" "$B/v1/profiles/match?vin=$OTHER" | py 'import json,sys; d=json.load(sys.stdin); print(d["id"], d["version"])')" "smoke-other 1"
check "list profiles" "$(body -H "Authorization: Bearer $PROF" "$B/v1/profiles" | py 'import json,sys; d=json.load(sys.stdin); print(sorted((p["id"],p["latest"]) for p in d["profiles"]), d["assignments"]["'$OTHER'"])')" "[('$PID', 2), ('smoke-big', 1), ('smoke-other', 1)] smoke-other@1"
check "hints need the profile token" "$(code -H "Authorization: Bearer $APP" "$B/v1/profiles/hints?vin=$OTHER")" 401
check "hints read the chunked profile" "$(body -H "Authorization: Bearer $PROF" "$B/v1/profiles/hints?vin=$OTHER" | py 'import json,sys; print([p["id"] for p in json.load(sys.stdin)["hints"]])')" "['smoke-big']"
py 'import json,sys; d=json.load(open(sys.argv[1])); c=d["grid"]["pages"][0]["cells"]; c[1].update(x=c[0]["x"], y=c[0]["y"]); print(json.dumps({"profile": d}))' profiles/starter.json >"$T/overlap.json"
check "check-layout needs the profile token" "$(code -X POST -H "Authorization: Bearer $APP" --data-binary @"$T/overlap.json" "$B/v1/profiles/check-layout")" 401
check "check-layout not for the read token" "$(code -X POST -H "Authorization: Bearer $RD" --data-binary @"$T/overlap.json" "$B/v1/profiles/check-layout")" 401
check "check-layout, Ranger -> ok" "$(py 'import json,sys; print(json.dumps({"profile": json.load(open(sys.argv[1]))}))' profiles/starter.json | curl -s -X POST -H "Authorization: Bearer $PROF" --data-binary @- "$B/v1/profiles/check-layout" | py 'import json,sys; print(json.load(sys.stdin)["ok"])')" True
check "check-layout, overlap -> not ok" "$(curl -s -X POST -H "Authorization: Bearer $PROF" --data-binary @"$T/overlap.json" "$B/v1/profiles/check-layout" | py 'import json,sys; print(json.load(sys.stdin)["ok"])')" False
check "check-layout bad size -> report error" "$(py 'import json,sys; d=json.load(open(sys.argv[1])); d["width"]=10; print(json.dumps(d))' "$T/overlap.json" | curl -s -X POST -H "Authorization: Bearer $PROF" --data-binary @- "$B/v1/profiles/check-layout" | py 'import json,sys; print(json.load(sys.stdin)["ok"])')" False
check "check-layout without profile -> 400" "$(code -X POST -H "Authorization: Bearer $PROF" -d '{"width":390}' "$B/v1/profiles/check-layout")" 400
check "check-layout stored nothing" "$(code -H "Authorization: Bearer $APP" "$B/v1/profiles/starter-cruise/1")" 404
check "revoke grant"                "$(code -X DELETE -H "Authorization: Bearer $PROF" "$B/v1/grants/$OTHER")" 200
py 'import json,sys; d=json.load(open(sys.argv[1])); d["id"]="smoke-parallel"; d["match"]["vins"]=["1FTFW1E50PFA00001"]; print(json.dumps(d))' profiles/starter.json >"$T/par.json"
for i in 1 2 3 4 5 6; do
  curl -s -X POST -H "Authorization: Bearer $PROF" --data-binary @"$T/par.json" "$B/v1/profiles" -o "$T/par-$i.out" &
done
wait
check "6 parallel publishes get versions 1..6" "$(cat "$T"/par-*.out | py 'import json,sys; print(sorted(json.loads(l)["version"] for l in sys.stdin.read().replace("}{","}\n{").splitlines()))')" "[1, 2, 3, 4, 5, 6]"
check "each parallel version stored whole" "$(for v in 1 2 3 4 5 6; do body -H "Authorization: Bearer $APP" "$B/v1/profiles/smoke-parallel/$v" | py 'import json,sys; print(json.load(sys.stdin)["version"], end=" ")'; done)" "1 2 3 4 5 6 "
check "Ranger profile file publishes" "$(code -X POST -H "Authorization: Bearer $PROF" --data-binary @profiles/starter.json "$B/v1/profiles")" 201
check "Ranger match" "$(body -H "Authorization: Bearer $APP" "$B/v1/profiles/match?vin=$RANGER" | py 'import json,sys; print(json.load(sys.stdin)["version"])')" 1
check "grant probe after revoke -> 403" "$(code -H "Authorization: Bearer $APP" "$B/v1/cars/$OTHER/grant")" 403
check "revoked vin -> 403"          "$(code -X PUT -H "Authorization: Bearer $APP" --data-binary @"$T/other.csv" "$B/v1/cars/$OTHER/trips/$ID.csv")" 403

echo "== MCP"
mcp() { curl -sf -X POST -H "Authorization: Bearer $RD" -H 'content-type: application/json' -H 'accept: application/json, text/event-stream' -d "$1" "$B/mcp"; }
mcp '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"smoke","version":"0"}}}' | grep -q '"tools"' && echo "ok   mcp initialize"
check "dashboard resource" "$(mcp '{"jsonrpc":"2.0","id":23,"method":"resources/read","params":{"uri":"carinsight://skills/carinsight-dashboard/SKILL.md"}}' | py 'import sys,json;print(json.load(sys.stdin)["result"]["contents"][0]["text"].strip())')" "$(cat crates/car-worker/skills/carinsight-dashboard/SKILL.md)"
check "unknown resource" "$(mcp '{"jsonrpc":"2.0","id":24,"method":"resources/read","params":{"uri":"carinsight://unknown"}}' | py 'import sys,json;print(json.load(sys.stdin)["error"]["code"])')" "-32002"
check "mcp native draw mapping" "$(mcp '{"jsonrpc":"2.0","id":22,"method":"tools/call","params":{"name":"check_draw","arguments":{"widget":{"id":"demo","type":"draw","title":"Speed","signal":"speed","draw":[{"rect":[0,0,["speed",0,200,0,100],20,"#ffff00",2]}]},"width":320,"data":{"speed":50}}}}' | py 'import json,sys; print(json.loads(json.load(sys.stdin)["result"]["content"][0]["text"])["commands"][0]["w"]==80)')" True
check "preset by available signals" "$(mcp '{"jsonrpc":"2.0","id":31,"method":"tools/call","params":{"name":"dashboard_library","arguments":{"kind":"page","signals":["speed"]}}}' | py 'import json,sys; print([x["id"] for x in json.loads(json.load(sys.stdin)["result"]["content"][0]["text"])["items"]])')" "['minimal']"
check "remap preset" "$(mcp '{"jsonrpc":"2.0","id":32,"method":"tools/call","params":{"name":"dashboard_library","arguments":{"id":"dial","bindings":{"speed":"road_speed"},"theme":"ember","prefix":"my_"}}}' | py 'import json,sys; d=json.loads(json.load(sys.stdin)["result"]["content"][0]["text"]);print(d["widgets"][0]["signal"], d["grid"]["pages"][0]["cells"][0]["widget"])')" "road_speed my_dial"
check "mcp canvas recipes" "$(mcp '{"jsonrpc":"2.0","id":21,"method":"tools/call","params":{"name":"widget_library","arguments":{"type":"canvas"}}}' | py 'import json,sys; d=json.loads(json.load(sys.stdin)["result"]["content"][0]["text"]); print(len(d["recipes"])>0 and all(w["type"]=="canvas" and w["layers"] for w in d["recipes"]))')" True
check "mcp tools, none can publish" "$(mcp '{"jsonrpc":"2.0","id":2,"method":"tools/list"}' | py 'import json,sys; print(sorted(t["name"] for t in json.load(sys.stdin)["result"]["tools"]))')" "['check_draw', 'check_layout', 'dashboard_library', 'dashboard_skill', 'get_trip_csv', 'get_trip_summary', 'list_cars', 'list_trips', 'live', 'widget_library']"
mcp '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"list_trips","arguments":{}}}' | grep -q "$ID" && echo "ok   mcp list_trips (Ranger, no vin)"
mcp '{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"get_trip_csv","arguments":{"trip_id":"'$ID'"}}}' | grep -q 'Engine RPM' && echo "ok   mcp get_trip_csv (Ranger, no vin)"
mcp '{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"list_cars","arguments":{}}}' | grep -q "$OTHER" && echo "ok   mcp list_cars"
check "mcp get_trip_csv other vin" "$(mcp '{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"get_trip_csv","arguments":{"trip_id":"'$ID'","vin":"'$OTHER'"}}}' | py 'import json,sys; print(json.load(sys.stdin)["result"]["content"][0]["text"].endswith("other car\n"))')" True
check "mcp summary other vin"      "$(mcp '{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"get_trip_summary","arguments":{"trip_id":"'$ID'","vin":"'$OTHER'"}}}' | py 'import json,sys; print(json.loads(json.load(sys.stdin)["result"]["content"][0]["text"])["vin"])')" "$OTHER"
check "mcp bad vin is an error"    "$(mcp '{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"live","arguments":{"vin":"nope"}}}' | py 'import json,sys; print(json.load(sys.stdin)["result"].get("isError"))')" True
check "mcp check_layout, overlap -> not ok" "$(py 'import json,sys; print(json.dumps({"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"check_layout","arguments":json.load(open(sys.argv[1]))}}))' "$T/overlap.json" | curl -sf -X POST -H "Authorization: Bearer $RD" -H 'content-type: application/json' -H 'accept: application/json, text/event-stream' --data-binary @- "$B/mcp" | py 'import json,sys; print(json.loads(json.load(sys.stdin)["result"]["content"][0]["text"])["ok"])')" False
echo "all passed"
