#!/usr/bin/env bash
# Extra sample data for manual testing (docker compose Redis).
#
#   db1  "shop": a realistic e-commerce app (products as JSON, carts, sessions
#        with TTL, rate limits, cache, queues, leaderboards, an activity stream)
#   db2  "edge": cases that stress the viewer (unicode, binary, huge values,
#        big collections that need paging, odd key names, keys about to expire)
#
#   scripts/seed-demo.sh
set -euo pipefail

r() { docker compose exec -T redis redis-cli "$@"; }
pipe() { docker compose exec -T redis redis-cli -n "$1" >/dev/null; }

# ---------------------------------------------------------------- db1: shop
echo "→ db1: shop"
r -n 1 FLUSHDB >/dev/null
{
  cats=(electronics books home toys sports)
  for i in $(seq 1 60); do
    cat=${cats[$((i % 5))]}
    price=$(( (i * 37) % 900 + 10 )).99
    stock=$(( (i * 13) % 50 ))
    echo "SET shop:product:$i '{\"id\":$i,\"name\":\"Product $i\",\"category\":\"$cat\",\"price\":$price,\"stock\":$stock,\"tags\":[\"$cat\",\"new\"],\"dimensions\":{\"w\":$((i % 40 + 5)),\"h\":$((i % 30 + 5))}}'"
    echo "SADD shop:category:$cat:products $i"
    echo "ZADD shop:products:by-price $price $i"
    echo "ZADD shop:products:best-sellers $(( (i * 7919) % 1000 )) product:$i"
  done
  for u in $(seq 1 40); do
    echo "HSET shop:customer:$u name 'Customer $u' email customer$u@shop.test country $([ $((u % 2)) -eq 0 ] && echo AR || echo UY) orders $((u % 9)) vip $([ $((u % 7)) -eq 0 ] && echo true || echo false)"
  done
  for c in $(seq 1 12); do
    echo "HSET shop:cart:$c product:$((c + 1)) $((c % 3 + 1)) product:$((c + 7)) 1"
    echo "EXPIRE shop:cart:$c $((c * 300))"
  done
  for s in a1 b2 c3 d4 e5 f6; do
    echo "SET shop:session:$s '{\"customer\":$((RANDOM % 40 + 1)),\"ip\":\"10.0.0.$((RANDOM % 255))\",\"agent\":\"Mozilla/5.0\"}' EX $((RANDOM % 3600 + 60))"
  done
  for ip in 10.0.0.1 10.0.0.2 10.0.0.3 192.168.1.10; do
    echo "SET shop:ratelimit:$ip $((RANDOM % 100)) EX 60"
  done
  echo "SET shop:cache:home:html '<html><body><h1>Shop</h1><p>cached page</p></body></html>' EX 900"
  echo "SET shop:cache:menu '[{\"label\":\"Home\",\"href\":\"/\"},{\"label\":\"Deals\",\"href\":\"/deals\"}]' EX 900"
  for j in $(seq 1 25); do echo "RPUSH shop:queue:emails '{\"to\":\"customer$j@shop.test\",\"template\":\"order-shipped\"}'"; done
  for j in $(seq 1 8); do echo "RPUSH shop:queue:failed 'job-$j: SMTP timeout'"; done
  echo "SET shop:config:maintenance false"
  echo "SET shop:config:currency USD"
  echo "INCRBY shop:stats:orders:today 342"
  echo "INCRBY shop:stats:visits:today 12873"
  echo "PFADD shop:stats:unique-visitors u1 u2 u3 u4 u5 u6 u7"
  echo "SET shop:lock:checkout:42 worker-3 PX 30000"
} | pipe 1
for e in order.created order.paid order.shipped order.created refund.requested order.paid; do
  r -n 1 XADD shop:events '*' type "$e" order "$((RANDOM % 500))" customer "$((RANDOM % 40 + 1))" >/dev/null
done
echo "  ✓ $(r -n 1 DBSIZE) keys"

# ---------------------------------------------------------------- db2: edge
echo "→ db2: edge cases"
r -n 2 FLUSHDB >/dev/null
{
  echo "SET 'edge:unicode:emoji' '🚀 redpeek ✨ — ñandú, 日本語, Ελληνικά'"
  echo "SET 'edge:key with spaces' 'keys can contain spaces'"
  echo "SET 'edge::double-separator' 'empty segment in the middle'"
  echo "SET ':leading-separator' 'starts with the separator'"
  echo "SET 'no-separator-at-all' 'a root-level key'"
  echo "SET edge:empty-string ''"
  echo "SET edge:number 3.14159"
  echo "SET edge:json:invalid '{\"almost\": json,'"
  echo "SET edge:json:array '[1,2,3,{\"nested\":[true,false,null]}]'"
  echo "SET edge:ttl:expires-in-20s 'watch me disappear (press r)' EX 20"
  echo "SET edge:ttl:expires-in-2m 'short-lived' EX 120"
  echo "SET edge:ttl:expires-in-1d 'long-lived' EX 86400"
  echo "SET edge:deep:a:b:c:d:e:f:g 'seven folders deep'"
  echo "HSET edge:hash:wide-values short x long '$(printf 'lorem ipsum %.0s' $(seq 1 40))'"
  echo "SADD edge:set:numbers $(seq -s ' ' 1 500)"
} | pipe 2
# huge string (≈200 KB) and binary data
printf 'line %05d of a very long string value\n' $(seq 1 5000) | docker compose exec -T redis redis-cli -n 2 -x SET edge:string:huge >/dev/null
printf '\x00\x01\x02\xff\xfePNG\r\n\x1a\n' | docker compose exec -T redis redis-cli -n 2 -x SET edge:binary >/dev/null
# big collections, generated server-side so they're instant
r -n 2 EVAL "
  for i=1,5000 do redis.call('RPUSH','edge:list:5k','item-'..i) end
  for i=1,2000 do redis.call('HSET','edge:hash:2k','field:'..i,'value '..i) end
  for i=1,3000 do redis.call('ZADD','edge:zset:3k',i*1.5,'member-'..i) end
  for i=1,1500 do redis.call('XADD','edge:stream:1500','*','n',i,'even',tostring(i%2==0)) end
  return 1" 0 >/dev/null
echo "  ✓ $(r -n 2 DBSIZE) keys"
echo "✓ done — run redpeek and press 1 or 2 to switch database"
