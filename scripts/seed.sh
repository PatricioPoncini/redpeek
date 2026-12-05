#!/usr/bin/env bash
# Loads sample data of every type into the dev Redis (docker compose).
#
#   scripts/seed.sh            # sample keys in db0
#   BULK=100000 scripts/seed.sh  # plus N extra keys to stress-test the UI
#   DB=2 scripts/seed.sh       # target another database
set -euo pipefail

DB="${DB:-0}"
BULK="${BULK:-0}"

cli() {
  docker compose exec -T redis redis-cli -n "$DB" "$@" >/dev/null
}

echo "→ seeding db$DB"

# strings
cli SET config:app:name "redpeek demo"
cli SET config:app:version "0.1.0"
cli SET config:feature-flags '{"darkMode":true,"beta":["search","export"],"limits":{"rps":100}}'
cli SET session:9f2c1 "user:1" EX 3600
cli SET session:a7d3e "user:2" EX 600
cli SET counter:visits 1337
cli SET greeting "hola
mundo
multi-line"

# hashes
for i in $(seq 1 25); do
  cli HSET "user:$i" name "User $i" email "user$i@example.com" plan "$([ $((i % 3)) -eq 0 ] && echo pro || echo free)" created_at "2026-0$(((i % 9) + 1))-1$((i % 9))"
done
cli HSET user:1:settings theme dark lang es notifications '{"email":true,"push":false}'

# lists
for i in $(seq 1 300); do echo "RPUSH queue:emails job-$i"; done | docker compose exec -T redis redis-cli -n "$DB" >/dev/null
cli LPUSH logs:api "GET /users 200" "POST /login 401" "GET /health 200"

# sets
cli SADD tags:popular redis rust tui terminal cli
cli SADD user:1:roles admin editor

# sorted sets
cli ZADD leaderboard:weekly 1500 alice 1320 bob 980 carol 2100 dave 1750.5 eve
for i in $(seq 1 150); do echo "ZADD leaderboard:all $((RANDOM % 5000)) player-$i"; done | docker compose exec -T redis redis-cli -n "$DB" >/dev/null

# streams
for event in signup login purchase logout; do
  cli XADD events:orders '*' type "$event" user "user:$((RANDOM % 25 + 1))" amount "$((RANDOM % 500))"
done

# bulk keys (generated server-side with Lua, so 100k is instant)
if [ "$BULK" -gt 0 ]; then
  echo "→ adding $BULK bulk keys"
  docker compose exec -T redis redis-cli -n "$DB" EVAL \
    "for i=1,tonumber(ARGV[1]) do redis.call('SET','bulk:'..(i%200)..':item:'..i, i) end return 1" \
    0 "$BULK" >/dev/null
fi

echo "✓ done: $(docker compose exec -T redis redis-cli -n "$DB" DBSIZE) keys in db$DB"
