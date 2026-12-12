#!/bin/bash
# Liga recuperação proativa (pageout) do DAMON pela interface sysfs, igual ao DAMON_RECLAIM:
# páginas sem acesso há IDADE_S segundos vão pro zram, com cota de 10 ms de CPU e 128 MiB por segundo.
IDADE_S=${1:-120}
D=/sys/kernel/mm/damon/admin/kdamonds
echo 1 > $D/nr_kdamonds; K=$D/0
echo 1 > $K/contexts/nr_contexts; C=$K/contexts/0
echo paddr > $C/operations
echo 5000 > $C/monitoring_attrs/intervals/sample_us
echo 100000 > $C/monitoring_attrs/intervals/aggr_us
echo 1000000 > $C/monitoring_attrs/intervals/update_us
echo 10 > $C/monitoring_attrs/nr_regions/min; echo 1000 > $C/monitoring_attrs/nr_regions/max
echo 1 > $C/targets/nr_targets
# regiões = trechos "System RAM" de /proc/iomem com mais de 1 GiB
R=(); while IFS='- :' read -r a b _; do s=$((16#$a)); e=$((16#$b + 1)); [ $((e-s)) -gt 1073741824 ] && R+=("$s $e"); done < <(grep "System RAM" /proc/iomem | sed 's/^ *//')
echo ${#R[@]} > $C/targets/0/regions/nr_regions
for i in "${!R[@]}"; do set -- ${R[$i]}; echo $1 > $C/targets/0/regions/$i/start; echo $2 > $C/targets/0/regions/$i/end; done
echo 1 > $C/schemes/nr_schemes; S=$C/schemes/0
echo pageout > $S/action
echo 4096 > $S/access_pattern/sz/min; echo 18446744073709551615 > $S/access_pattern/sz/max
echo 0 > $S/access_pattern/nr_accesses/min; echo 0 > $S/access_pattern/nr_accesses/max
echo $((IDADE_S*10)) > $S/access_pattern/age/min; echo 4294967295 > $S/access_pattern/age/max
echo ${QMS:-10} > $S/quotas/ms; echo $((128<<20)) > $S/quotas/bytes; echo 1000 > $S/quotas/reset_interval_ms
echo none > $S/watermarks/metric
echo on > $K/state; cat $K/pid
