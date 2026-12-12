# NulaOS: mostra no login o recado do nula-guarda (atualização desfeita etc.)
if [ -s /var/lib/nula-guarda/aviso ]; then
	printf '\n\033[1mnula-guarda:\033[0m\n'
	cat /var/lib/nula-guarda/aviso
	printf '(nula-guarda ciente apaga este aviso)\n\n'
fi
