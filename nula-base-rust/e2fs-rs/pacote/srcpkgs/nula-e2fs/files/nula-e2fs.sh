# /etc/profile.d/nula-e2fs.sh — NulaOS: lsattr, chattr e filefrag em Rust, OPT-IN.
# Por padrão não faz nada. Pra usar:  export NULA_E2FS=1  (no ~/.profile, antes do login)
# Ou chame direto: /usr/lib/nula/e2fs/bin/lsattr (e as outras da mesma pasta). O e2label (só
# leitura de imagem em arquivo) fica sem link: /usr/lib/nula/e2fs/bin/nula-e2fs e2label IMAGEM
# O que o Rust não faz (-V, tradução, e2label que escreve ou com imagem montada/estranha) ele
# passa pro programa em C do e2fsprogs, em /usr/bin, com os mesmos argumentos.
# Os scripts do sistema (boot, xbps) usam o PATH deles e continuam no C.
if [ "${NULA_E2FS:-0}" = 1 ]; then
	case ":$PATH:" in
		*:/usr/lib/nula/e2fs/bin:*) ;;
		*) PATH="/usr/lib/nula/e2fs/bin:$PATH" ;;
	esac
fi
