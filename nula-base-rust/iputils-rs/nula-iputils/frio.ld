/* nula-iputils: o código e os textos do arping e do clockdiff (seções "nula_frio" e
 * "nula_frio_ro", marcadas com #[link_section] e csf!/trf!) vão pra segmentos próprios,
 * depois do .bss. O kernel mapeia o arquivo em blocos de 64 KB ("fault-around") dentro de
 * cada segmento, então código que fica no mesmo segmento entra na RAM mesmo sem ser usado.
 * Separado assim, o tracepath só carrega as páginas dele e fica com o mesmo RSS do C. */
SECTIONS {
  nula_frio : { *(nula_frio) }
  nula_frio_ro : { *(nula_frio_ro) }
} INSERT AFTER .bss;
