t=$(mktemp); echo um > "$t"; echo dois >> "$t"; cat < "$t"; wc -l < "$t" | tr -d ' '
cat <<FIM
heredoc $HOME_X ${t:+tem}
FIM
cat <<'FIM'
literal $nada
FIM
cat <<-FIM
	com tab removido
	FIM
exec 3>"$t"; echo fd3 >&3; exec 3>&-; cat "$t"; { echo a; echo b >&2; } 2>&1 | sort; rm -f "$t"
echo erro 1>&2 2>/dev/null; ls /nao/existe 2>/dev/null || echo "ls falhou"
