/* radv-compila: mede quanto tempo o driver Vulkan leva pra compilar pipelines.
 * Roda sem placa de vídeo: com RADV_FORCE_FAMILY=polaris10 o RADV usa um "dispositivo nulo"
 * e compila os shaders de verdade pra RX 580, só não executa nada.
 * Uso: radv-compila LISTA RODADAS
 *   LISTA: uma linha por pipeline, "comp X.spv" ou "gfx V.spv F.spv".
 * Saída: uma linha por pipeline com a mediana em microssegundos, e o total. */
#include <vulkan/vulkan.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdint.h>
#include <time.h>

#define MAXID 65536
#define CHECK(x) do { VkResult r_ = (x); if (r_ != VK_SUCCESS) { fprintf(stderr, "%s:%d %s = %d\n", __FILE__, __LINE__, #x, r_); return -1; } } while (0)

typedef struct { uint32_t *w; size_t n; } Spv;
typedef struct { int set, binding, type, count; } Bind;
typedef struct { int loc; VkFormat fmt; uint32_t size; } Io;

static Spv ler(const char *p) {
    Spv s = {0}; FILE *f = fopen(p, "rb"); if (!f) { perror(p); exit(1); }
    fseek(f, 0, SEEK_END); long n = ftell(f); fseek(f, 0, SEEK_SET);
    s.w = malloc(n); if (fread(s.w, 1, n, f) != (size_t)n) exit(1); fclose(f); s.n = n / 4; return s;
}

/* reflexão mínima de SPIR-V: descritores, entradas do vertex e saídas do fragment */
typedef struct {
    int op[MAXID]; uint32_t *ins[MAXID];
    int set[MAXID], bind[MAXID], loc[MAXID], builtin[MAXID], bufblock[MAXID];
    uint32_t cval[MAXID];
} Refl;
static Refl R;

static int strip_arr(uint32_t t, int *count) {
    *count = 1;
    while (R.op[t] == 28 || R.op[t] == 29) { if (R.op[t] == 28) *count *= R.cval[R.ins[t][3]]; t = R.ins[t][2]; }
    return t;
}
static VkFormat fmt_de(uint32_t t, uint32_t *size, int saida) {
    int comps = 1; if (R.op[t] == 23) { comps = R.ins[t][3]; t = R.ins[t][2]; }
    int kind = R.op[t] == 22 ? 0 : (R.ins[t][3] ? 1 : 2); /* 0 float, 1 int, 2 uint */
    *size = 4 * comps;
    if (saida) return kind == 0 ? VK_FORMAT_R16G16B16A16_SFLOAT : kind == 1 ? VK_FORMAT_R32G32B32A32_SINT : VK_FORMAT_R32G32B32A32_UINT;
    static const VkFormat F[3][4] = {
        {VK_FORMAT_R32_SFLOAT, VK_FORMAT_R32G32_SFLOAT, VK_FORMAT_R32G32B32_SFLOAT, VK_FORMAT_R32G32B32A32_SFLOAT},
        {VK_FORMAT_R32_SINT, VK_FORMAT_R32G32_SINT, VK_FORMAT_R32G32B32_SINT, VK_FORMAT_R32G32B32A32_SINT},
        {VK_FORMAT_R32_UINT, VK_FORMAT_R32G32_UINT, VK_FORMAT_R32G32B32_UINT, VK_FORMAT_R32G32B32A32_UINT}};
    return F[kind][comps - 1];
}
/* devolve número de bindings achados; preenche entradas (vertex) ou saídas (fragment) */
static int refletir(Spv s, Bind *b, int nb, Io *io, int *nio) {
    memset(&R, 0, sizeof R); for (int i = 0; i < MAXID; i++) R.set[i] = R.bind[i] = R.loc[i] = R.builtin[i] = -1;
    int model = -1; *nio = 0;
    for (size_t i = 5; i < s.n;) {
        uint32_t *in = s.w + i; int op = in[0] & 0xffff, wc = in[0] >> 16; if (!wc) break;
        if (op == 15 && model < 0) model = in[1];
        if (op == 71) { int t = in[1], d = in[2];
            if (d == 34) R.set[t] = in[3]; else if (d == 33) R.bind[t] = in[3]; else if (d == 30) R.loc[t] = in[3];
            else if (d == 11) R.builtin[t] = in[3]; else if (d == 3) R.bufblock[t] = 1; }
        if (op == 43) R.cval[in[2]] = in[3];
        if ((op >= 19 && op <= 32) && in[1] < MAXID) { R.op[in[1]] = op; R.ins[in[1]] = in; }
        if (op == 59) { int id = in[2], sc = in[3], pt = in[1]; int t = R.ins[pt][3], cnt;
            t = strip_arr(t, &cnt);
            if ((sc == 0 || sc == 2 || sc == 12) && R.set[id] >= 0) {
                int ty = -1;
                if (R.op[t] == 27) ty = VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER;
                else if (R.op[t] == 26) ty = VK_DESCRIPTOR_TYPE_SAMPLER;
                else if (R.op[t] == 25) { int dim = R.ins[t][3], sm = R.ins[t][7];
                    ty = sm == 2 ? (dim == 5 ? VK_DESCRIPTOR_TYPE_STORAGE_TEXEL_BUFFER : VK_DESCRIPTOR_TYPE_STORAGE_IMAGE)
                       : dim == 5 ? VK_DESCRIPTOR_TYPE_UNIFORM_TEXEL_BUFFER : dim == 6 ? VK_DESCRIPTOR_TYPE_INPUT_ATTACHMENT : VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE; }
                else if (R.op[t] == 30) ty = (sc == 12 || R.bufblock[t]) ? VK_DESCRIPTOR_TYPE_STORAGE_BUFFER : VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER;
                if (ty >= 0 && nb < 64) { b[nb].set = R.set[id]; b[nb].binding = R.bind[id]; b[nb].type = ty; b[nb].count = cnt ? cnt : 1; nb++; }
            }
            if (((sc == 1 && model == 0) || (sc == 3 && model == 4)) && R.loc[id] >= 0 && R.builtin[id] < 0 && *nio < 16) {
                io[*nio].loc = R.loc[id]; io[*nio].fmt = fmt_de(t, &io[*nio].size, sc == 3); (*nio)++;
            }
        }
        i += wc;
    }
    return nb;
}

static double agora(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec * 1e6 + t.tv_nsec / 1e3; }
static int cmpd(const void *a, const void *b) { double x = *(double *)a, y = *(double *)b; return x < y ? -1 : x > y; }

static VkDevice dev;
static VkShaderModule modulo(Spv s) {
    VkShaderModuleCreateInfo ci = {VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, 0, 0, s.n * 4, s.w};
    VkShaderModule m; if (vkCreateShaderModule(dev, &ci, 0, &m)) { fprintf(stderr, "modulo falhou\n"); exit(1); } return m;
}
static VkPipelineLayout layout_de(Bind *b, int nb) {
    VkDescriptorSetLayout sl[8] = {0}; int maxset = -1;
    for (int i = 0; i < nb; i++) if (b[i].set > maxset) maxset = b[i].set;
    for (int s = 0; s <= maxset; s++) {
        VkDescriptorSetLayoutBinding lb[64]; int n = 0;
        for (int i = 0; i < nb; i++) if (b[i].set == s) { int dup = 0;
            for (int j = 0; j < n; j++) if ((int)lb[j].binding == b[i].binding) dup = 1;
            if (!dup) lb[n++] = (VkDescriptorSetLayoutBinding){b[i].binding, b[i].type, b[i].count, VK_SHADER_STAGE_ALL, 0}; }
        VkDescriptorSetLayoutCreateInfo ci = {VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, 0, 0, n, lb};
        vkCreateDescriptorSetLayout(dev, &ci, 0, &sl[s]);
    }
    VkPushConstantRange pr = {VK_SHADER_STAGE_ALL, 0, 256};
    VkPipelineLayoutCreateInfo ci = {VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, 0, 0, maxset + 1, sl, 1, &pr};
    VkPipelineLayout pl; vkCreatePipelineLayout(dev, &ci, 0, &pl); return pl;
}

int main(int argc, char **argv) {
    if (argc < 3) { fprintf(stderr, "uso: %s LISTA RODADAS\n", argv[0]); return 2; }
    int rodadas = atoi(argv[2]);
    VkApplicationInfo ai = {VK_STRUCTURE_TYPE_APPLICATION_INFO, 0, "radv-compila", 1, 0, 0, VK_API_VERSION_1_3};
    VkInstanceCreateInfo ici = {VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, 0, 0, &ai};
    VkInstance inst; CHECK(vkCreateInstance(&ici, 0, &inst));
    uint32_t np = 1; VkPhysicalDevice pd; vkEnumeratePhysicalDevices(inst, &np, &pd);
    if (!np) { fprintf(stderr, "nenhum dispositivo (faltou RADV_FORCE_FAMILY?)\n"); return 1; }
    VkPhysicalDeviceProperties pp; vkGetPhysicalDeviceProperties(pd, &pp); fprintf(stderr, "dispositivo: %s\n", pp.deviceName);
    float pri = 1; VkDeviceQueueCreateInfo qci = {VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, 0, 0, 0, 1, &pri};
    VkPhysicalDeviceVulkan13Features f13 = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_3_FEATURES}; f13.dynamicRendering = 1;
    VkDeviceCreateInfo dci = {VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, &f13, 0, 1, &qci};
    CHECK(vkCreateDevice(pd, &dci, 0, &dev));

    FILE *lf = fopen(argv[1], "r"); if (!lf) { perror(argv[1]); return 1; }
    char linha[1024]; double total = 0; int n = 0, falhas = 0;
    while (fgets(linha, sizeof linha, lf)) {
        char tipo[8], a[480], b2[480] = ""; if (sscanf(linha, "%7s %479s %479s", tipo, a, b2) < 2) continue;
        Bind binds[64]; int nb = 0; Io io[16]; int nio; double *t = calloc(rodadas, sizeof(double)); int ok = 1;
        if (!strcmp(tipo, "comp")) {
            Spv s = ler(a); nb = refletir(s, binds, 0, io, &nio); VkPipelineLayout pl = layout_de(binds, nb); VkShaderModule m = modulo(s);
            for (int r = 0; r < rodadas && ok; r++) {
                VkComputePipelineCreateInfo ci = {VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO};
                ci.stage = (VkPipelineShaderStageCreateInfo){VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, 0, 0, VK_SHADER_STAGE_COMPUTE_BIT, m, "main"};
                ci.layout = pl; VkPipeline p; double t0 = agora();
                if (vkCreateComputePipelines(dev, 0, 1, &ci, 0, &p)) ok = 0; else { t[r] = agora() - t0; vkDestroyPipeline(dev, p, 0); }
            }
        } else {
            Spv vs = ler(a), fs = ler(b2); Io vin[16], fout[16]; int nvin, nfout;
            nb = refletir(vs, binds, 0, vin, &nvin); nb = refletir(fs, binds, nb, fout, &nfout);
            VkPipelineLayout pl = layout_de(binds, nb); VkShaderModule mv = modulo(vs), mf = modulo(fs);
            VkVertexInputBindingDescription vb[16]; VkVertexInputAttributeDescription va[16];
            for (int i = 0; i < nvin; i++) { vb[i] = (VkVertexInputBindingDescription){i, vin[i].size, 0}; va[i] = (VkVertexInputAttributeDescription){vin[i].loc, i, vin[i].fmt, 0}; }
            int ncol = 0; VkFormat cf[8]; for (int i = 0; i < 8; i++) cf[i] = VK_FORMAT_UNDEFINED;
            for (int i = 0; i < nfout; i++) { if (fout[i].loc + 1 > ncol) ncol = fout[i].loc + 1; cf[fout[i].loc] = fout[i].fmt; }
            for (int i = 0; i < ncol; i++) if (!cf[i]) cf[i] = VK_FORMAT_R8G8B8A8_UNORM;
            VkPipelineColorBlendAttachmentState cb[8]; memset(cb, 0, sizeof cb); for (int i = 0; i < 8; i++) cb[i].colorWriteMask = 0xf;
            VkPipelineShaderStageCreateInfo st[2] = {
                {VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, 0, 0, VK_SHADER_STAGE_VERTEX_BIT, mv, "main"},
                {VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, 0, 0, VK_SHADER_STAGE_FRAGMENT_BIT, mf, "main"}};
            VkPipelineVertexInputStateCreateInfo vi = {VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO, 0, 0, nvin, vb, nvin, va};
            VkPipelineInputAssemblyStateCreateInfo ia = {VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO, 0, 0, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST};
            VkPipelineViewportStateCreateInfo vp = {VK_STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO, 0, 0, 1, 0, 1, 0};
            VkPipelineRasterizationStateCreateInfo rs = {VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO}; rs.lineWidth = 1;
            VkPipelineMultisampleStateCreateInfo ms = {VK_STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO}; ms.rasterizationSamples = 1;
            VkPipelineColorBlendStateCreateInfo bs = {VK_STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO}; bs.attachmentCount = ncol; bs.pAttachments = cb;
            VkDynamicState dyn[2] = {VK_DYNAMIC_STATE_VIEWPORT, VK_DYNAMIC_STATE_SCISSOR};
            VkPipelineDynamicStateCreateInfo ds = {VK_STRUCTURE_TYPE_PIPELINE_DYNAMIC_STATE_CREATE_INFO, 0, 0, 2, dyn};
            VkPipelineRenderingCreateInfo ri = {VK_STRUCTURE_TYPE_PIPELINE_RENDERING_CREATE_INFO, 0, 0, ncol, cf};
            VkGraphicsPipelineCreateInfo ci = {VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO, &ri, 0, 2, st, &vi, &ia, 0, &vp, &rs, &ms, 0, &bs, &ds, pl};
            for (int r = 0; r < rodadas && ok; r++) {
                VkPipeline p; double t0 = agora();
                if (vkCreateGraphicsPipelines(dev, 0, 1, &ci, 0, &p)) ok = 0; else { t[r] = agora() - t0; vkDestroyPipeline(dev, p, 0); }
            }
        }
        if (!ok) { printf("FALHOU %s %s\n", a, b2); falhas++; continue; }
        qsort(t, rodadas, sizeof(double), cmpd); double med = t[rodadas / 2];
        printf("%10.0f us  %s %s\n", med, a, b2); total += med; n++; free(t);
    }
    printf("TOTAL %.0f us em %d pipelines (%d falharam)\n", total, n, falhas);
    return 0;
}
