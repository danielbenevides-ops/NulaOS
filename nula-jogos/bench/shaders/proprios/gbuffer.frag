#version 450
layout(location=0) in vec3 vN; layout(location=1) in vec2 vUV; layout(location=2) in vec4 vCur; layout(location=3) in vec4 vPrev;
layout(set=1,binding=0) uniform sampler2D albedo; layout(set=1,binding=1) uniform sampler2D rough;
layout(location=0) out vec4 oAlb; layout(location=1) out vec4 oN; layout(location=2) out vec2 oVel;
vec2 octEnc(vec3 n){ n/=abs(n.x)+abs(n.y)+abs(n.z); vec2 r=n.z>=0?n.xy:(1-abs(n.yx))*sign(n.xy); return r*.5+.5; }
void main(){ vec4 a=texture(albedo,vUV); if(a.a<0.3) discard; oAlb=a; oN=vec4(octEnc(normalize(vN)),texture(rough,vUV).rg); oVel=(vCur.xy/vCur.w-vPrev.xy/vPrev.w)*.5; }
