#version 450
layout(location=0) in vec2 uv; layout(location=0) out float ao;
layout(set=0,binding=0) uniform sampler2D depthTex; layout(set=0,binding=1) uniform sampler2D normalTex; layout(set=0,binding=2) uniform sampler2D noiseTex;
layout(set=0,binding=3) uniform K { vec4 samples[32]; mat4 proj; mat4 invProj; vec2 noiseScale; float radius; float bias; } k;
vec3 viewPos(vec2 t){ float d=texture(depthTex,t).r; vec4 p=k.invProj*vec4(t*2-1,d,1); return p.xyz/p.w; }
void main(){ vec3 P=viewPos(uv); vec3 N=normalize(texture(normalTex,uv).xyz*2-1); vec3 r=normalize(texture(noiseTex,uv*k.noiseScale).xyz*2-1);
 vec3 T=normalize(r-N*dot(r,N)); mat3 TBN=mat3(T,cross(N,T),N); float occ=0;
 for(int i=0;i<32;i++){ vec3 s=P+TBN*k.samples[i].xyz*k.radius; vec4 o=k.proj*vec4(s,1); o.xy=o.xy/o.w*.5+.5; float sd=viewPos(o.xy).z; float rc=smoothstep(0,1,k.radius/abs(P.z-sd)); occ+=(sd>=s.z+k.bias?1:0)*rc; }
 ao=1-occ/32; }
