sleep 0.2 & p=$!; wait $p; echo "wait rc=$?"
( sleep 0.1; exit 4 ) & wait $!; echo "rc=$?"
for i in 1 2 3; do echo $i & done; wait; echo todos
kill -0 $$ && echo vivo; echo $(( $(jobs -p | wc -l) ))
