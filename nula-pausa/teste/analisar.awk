# Lê o log do jogo_falso ("q N inicio_ms dur_ms") e mede a volta a partir de V (ms, relógio
# de parede, momento em que o "voltar" foi pedido). Imprime:
#   ultimo_antes  primeiro_depois  ms_ate_1o_quadro  ms_ate_ritmo  pior_quadro_ms
# O quadro que estava no meio quando pausou não entra no "pior" (a duração dele é a pausa).
# ritmo = 30 quadros seguidos com menos de 20 ms de trabalho e menos de 25 ms entre eles.
$1 == "q" {
    fim = $3 + $4
    if (fim < V) { antes = $2; next }
    d = $4
    if (depois == "") { depois = $2; primeiro = fim - V }
    if ($3 >= V && d > pior) pior = d
    if (d < 20 && (ultimo == "" || fim - ultimo < 25)) {
        if (seq == 0) ini = fim
        seq++
        if (seq == 30 && ritmo == "") ritmo = ini - V
    } else seq = 0
    ultimo = fim
}
END { printf "%s %s %.0f %.0f %.1f\n", antes, depois, primeiro, ritmo, pior }
