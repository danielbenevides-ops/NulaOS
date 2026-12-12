# Cria um sysfs de mentira (Ryzen 5 4600G + RX 580) e imita o kernel no pp_power_profile_mode.
import os, sys, time
R = sys.argv[1]
NOMES = ["BOOTUP_DEFAULT","3D_FULL_SCREEN","POWER_SAVING","VIDEO","VR","COMPUTE","CUSTOM"]
def tabela(cur):
    s = "NUM        MODE_NAME     SCLK_UP_HYST   SCLK_DOWN_HYST\n"
    for i,n in enumerate(NOMES):
        s += "%3d %14s %s:        0              100\n" % (i, n, "*" if i==cur else " ")
    return s
def w(p, v):
    p = os.path.join(R, p.lstrip("/")); os.makedirs(os.path.dirname(p), exist_ok=True)
    open(p, "w").write(v + "\n")
if sys.argv[2] == "criar":
    for c in range(12):
        b = f"/sys/devices/system/cpu/cpu{c}/cpufreq/"
        w(b+"scaling_driver", "amd-pstate-epp"); w(b+"scaling_governor", "powersave")
        w(b+"energy_performance_preference", "balance_performance")
        w(b+"energy_performance_available_preferences", "default performance balance_performance balance_power power")
    w("/sys/devices/system/cpu/cpufreq/boost", "1")
    g = "/sys/class/drm/card1/device/"
    w(g+"power_dpm_force_performance_level", "auto")
    w(g+"pp_power_profile_mode", tabela(0).rstrip("\n"))
    h = g+"hwmon/hwmon3/"
    w(h+"power1_cap", "145000000"); w(h+"power1_cap_default", "145000000")
    w(h+"power1_cap_min", "0"); w(h+"power1_cap_max", "175000000")
    w("/sys/class/drm/card1-DP-1/status", "connected")
    w("/proc/sys/vm/compaction_proactiveness", "20")
    # sinais novos
    w(g+"gpu_busy_percent", "0")
    w("/proc/pressure/cpu", "some avg10=0.00 avg60=0.00 avg300=0.00 total=0\nfull avg10=0.00 avg60=0.00 avg300=0.00 total=0")
    w("/proc/asound/card0/pcm0p/sub0/status", "closed")
    os.makedirs(os.path.join(R, "dev/input"), exist_ok=True)
    # event0 = teclado (EV_SYN|EV_KEY|EV_MSC|EV_LED|EV_REP), event1 = acelerômetro (EV_SYN|EV_ABS)
    for n, ev in (("event0", "120013"), ("event1", "9")):
        os.mkfifo(os.path.join(R, "dev/input", n))
        w(f"/sys/class/input/{n}/device/capabilities/ev", ev)
    w("/proc/sys/vm/max_map_count", "65530")
else:  # emular: número escrito vira tabela; perfil sem nível manual é erro
    p = os.path.join(R, "sys/class/drm/card1/device/pp_power_profile_mode")
    n = os.path.join(R, "sys/class/drm/card1/device/power_dpm_force_performance_level")
    erros = open(os.path.join(R, "erros-kernel"), "a")
    while True:
        t = open(p).read().strip()
        if t.isdigit():
            if open(n).read().strip() != "manual":
                erros.write("perfil escrito sem manual\n"); erros.flush()
            open(p, "w").write(tabela(int(t)))
        time.sleep(0.02)
