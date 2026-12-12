// Só pro teste: finge uma sessão do logind ("c1", ativa, seat0) pros processos
// do usuário FALSO_UID, porque a sandbox não tem systemd-logind/elogind e o
// polkit-gnome se recusa a subir sem sessão. Carregado com LD_PRELOAD no
// polkitd e nos agentes. No NulaOS de verdade quem faz isso é o elogind.
#define _GNU_SOURCE
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <sys/eventfd.h>
#include <sys/types.h>
static uid_t alvo(void){const char*s=getenv("FALSO_UID");return s?(uid_t)atoi(s):1000;}
static int uid_de(pid_t p, uid_t*u){char c[64],l[256];snprintf(c,64,"/proc/%d/status",p?p:getpid());FILE*f=fopen(c,"r");if(!f)return -ESRCH;
 while(fgets(l,256,f))if(!strncmp(l,"Uid:",4)){sscanf(l+4,"%*u %u",u);fclose(f);return 0;}fclose(f);return -ESRCH;}
static pid_t pid_do_fd(int fd){char c[64],l[256];snprintf(c,64,"/proc/self/fdinfo/%d",fd);FILE*f=fopen(c,"r");pid_t p=-1;if(!f)return -1;
 while(fgets(l,256,f))if(!strncmp(l,"Pid:",4))p=atoi(l+4);fclose(f);return p;}
int sd_pid_get_owner_uid(pid_t p, uid_t*u){return uid_de(p,u);}
int sd_pidfd_get_owner_uid(int fd, uid_t*u){return uid_de(pid_do_fd(fd),u);}
int sd_pid_get_session(pid_t p, char**s){uid_t u;if(uid_de(p,&u)<0||u!=alvo())return -ENODATA;if(s)*s=strdup("c1");return 0;}
int sd_pidfd_get_session(int fd, char**s){return sd_pid_get_session(pid_do_fd(fd),s);}
int sd_session_get_uid(const char*s, uid_t*u){if(strcmp(s,"c1"))return -ENXIO;*u=alvo();return 0;}
int sd_session_is_active(const char*s){return strcmp(s,"c1")?-ENXIO:1;}
int sd_session_get_seat(const char*s, char**seat){if(strcmp(s,"c1"))return -ENXIO;*seat=strdup("seat0");return 0;}
int sd_uid_get_state(uid_t u, char**st){*st=strdup(u==alvo()?"active":"offline");return 0;}
int sd_uid_get_display(uid_t u, char**s){if(u!=alvo())return -ENODATA;*s=strdup("c1");return 0;}
static int mfd=-1;
int sd_login_monitor_new(const char*c, void**m){if(mfd<0)mfd=eventfd(0,EFD_CLOEXEC|EFD_NONBLOCK);*m=(void*)1;return 0;}
int sd_login_monitor_get_fd(void*m){return mfd;}
int sd_login_monitor_flush(void*m){return 0;}
void*sd_login_monitor_unref(void*m){return 0;}
