f() { local x=1; return 3; }; f; echo "rc=$?"
case "foo.tar.gz" in *.tar.gz) echo tgz;; *) echo outro;; esac
i=0; while [ $i -lt 3 ]; do i=$((i+1)); [ $i = 2 ] && continue; echo "i=$i"; done
until false; do break; done; echo fim-until
(exit 7); echo "sub=$?"; ! true; echo "neg=$?"
true && echo e1 || echo e2; false || echo ou
OPTIND=1; set -- -a -b val arq; while getopts ab: o; do echo "opt=$o arg=${OPTARG:-}"; done; shift $((OPTIND-1)); echo "resto=$*"
