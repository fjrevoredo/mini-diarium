#!/usr/bin/env bash
# Check the four production hosts against the PR #361 domain table.
# Usage: bash check-domains.sh
set -u
pass=0; fail=0

check() { # url expected_status expected_location(or -)
  local url=$1 want=$2 loc=$3
  local out status location
  out=$(curl -sS -o /dev/null -D - --max-time 15 "$url" 2>&1)
  status=$(printf '%s' "$out" | awk 'toupper($1) ~ /^HTTP/ {s=$2} END {print s}')
  location=$(printf '%s' "$out" | awk 'tolower($1)=="location:" {print $2}' | tr -d '\r')
  if [[ "$status" == "$want" && ( "$loc" == "-" || "$location" == "$loc" ) ]]; then
    echo "PASS $url -> $status ${location}"; pass=$((pass+1))
  else
    echo "FAIL $url -> got $status '${location}', want $want '${loc}'"; fail=$((fail+1))
  fi
}

check https://mini-diarium.com/ 200 -
check https://www.mini-diarium.com/ 200 -
check "https://mini-diarium.com/docs/getting-started/?x=1" 301 "https://fenmark.app/docs/getting-started/?x=1"
check https://www.fenmark.app/blog/ 301 https://fenmark.app/blog/
check https://fenmark.app/ 200 -
check https://fenmark.app/legacy-domain/ 404 -

echo "--- transition page marker on mini-diarium.com/"
curl -sS --max-time 15 https://mini-diarium.com/ | grep -i -o -m1 'fenmark[^<"]*' || echo "FAIL no Fenmark text"
echo "--- security headers on fenmark.app/"
curl -sS -o /dev/null -D - --max-time 15 https://fenmark.app/ | grep -i -E '^(x-frame-options|x-content-type-options|referrer-policy|content-security-policy):' || echo "FAIL no headers"

echo "pass=$pass fail=$fail"
