#version 450
layout(location=0) in vec3 vWorld; layout(location=1) in vec3 vN; layout(location=2) in vec4 vT; layout(location=3) in vec2 vUV; layout(location=4) in vec4 vShadow[4];
layout(set=0,binding=0) uniform Camera { mat4 viewProj; mat4 view; vec4 camPos; mat4 lightViewProj[4]; } cam;
struct Light { vec4 posRadius; vec4 colorInt; vec4 dirAngle; };
layout(set=0,binding=1) readonly buffer Lights { uint count; Light l[]; } lights;
layout(set=1,binding=0) uniform sampler2D albedoTex; layout(set=1,binding=1) uniform sampler2D normalTex; layout(set=1,binding=2) uniform sampler2D ormTex;
layout(set=0,binding=2) uniform sampler2DArrayShadow shadowMap; layout(set=0,binding=3) uniform samplerCube irradiance; layout(set=0,binding=4) uniform samplerCube prefiltered; layout(set=0,binding=5) uniform sampler2D brdfLut;
layout(location=0) out vec4 outColor;
const float PI=3.14159265;
float D_GGX(float NdH,float r){float a=r*r;float a2=a*a;float d=NdH*NdH*(a2-1)+1;return a2/(PI*d*d);}
float G_Smith(float NdV,float NdL,float r){float k=(r+1)*(r+1)/8;return (NdV/(NdV*(1-k)+k))*(NdL/(NdL*(1-k)+k));}
vec3 F_Schlick(float c,vec3 F0){return F0+(1-F0)*pow(1-c,5);}
float shadow(vec3 p){ float vz=-(cam.view*vec4(p,1)).z; int c= vz<10?0:vz<30?1:vz<80?2:3; vec4 s=vShadow[c]; s.xyz/=s.w; s.xy=s.xy*0.5+0.5; float sum=0;
 for(int x=-2;x<=2;x++)for(int y=-2;y<=2;y++) sum+=texture(shadowMap,vec4(s.xy+vec2(x,y)/2048.0,c,s.z-0.002)); return sum/25.0;}
void main(){ vec4 alb=texture(albedoTex,vUV); if(alb.a<0.5) discard; vec3 orm=texture(ormTex,vUV).rgb; vec3 tn=texture(normalTex,vUV).xyz*2-1;
 vec3 B=cross(vN,vT.xyz)*vT.w; vec3 N=normalize(mat3(vT.xyz,B,vN)*tn); vec3 V=normalize(cam.camPos.xyz-vWorld); float NdV=max(dot(N,V),1e-4);
 vec3 F0=mix(vec3(0.04),alb.rgb,orm.b); vec3 Lo=vec3(0); float sh=shadow(vWorld);
 for(uint i=0;i<lights.count;i++){ Light L=lights.l[i]; vec3 Ld=L.posRadius.xyz-vWorld; float dist=length(Ld); if(dist>L.posRadius.w) continue; Ld/=dist;
  float att=clamp(1-pow(dist/L.posRadius.w,4),0,1)/(dist*dist+1); float spot=L.dirAngle.w>0?smoothstep(L.dirAngle.w,L.dirAngle.w+0.1,dot(-Ld,L.dirAngle.xyz)):1;
  vec3 H=normalize(V+Ld); float NdL=max(dot(N,Ld),0); float NdH=max(dot(N,H),0); vec3 F=F_Schlick(max(dot(H,V),0),F0);
  vec3 spec=D_GGX(NdH,orm.g)*G_Smith(NdV,NdL,orm.g)*F/(4*NdV*NdL+1e-4); vec3 kd=(1-F)*(1-orm.b);
  Lo+=(kd*alb.rgb/PI+spec)*L.colorInt.rgb*L.colorInt.w*NdL*att*spot*(i==0u?sh:1.0); }
 vec3 F=F_Schlick(NdV,F0); vec3 R=reflect(-V,N); vec3 pre=textureLod(prefiltered,R,orm.g*6).rgb; vec2 bl=texture(brdfLut,vec2(NdV,orm.g)).rg;
 vec3 amb=((1-F)*(1-orm.b)*texture(irradiance,N).rgb*alb.rgb+pre*(F*bl.x+bl.y))*orm.r;
 vec3 c=Lo+amb; c=c*(2.51*c+0.03)/(c*(2.43*c+0.59)+0.14); outColor=vec4(pow(c,vec3(1/2.2)),alb.a); }
