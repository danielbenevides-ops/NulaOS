/* LD_PRELOAD do teste do w: time() devolve FAKE_NOW, pra que IDLE e LOGIN@ não dependam do
 * segundo em que cada w rodou. */
#include <stdlib.h>
#include <time.h>
time_t time(time_t *t)
{
    const char *s = getenv("FAKE_NOW");
    time_t v = s ? (time_t)atoll(s) : 0;
    if (t)
        *t = v;
    return v;
}
