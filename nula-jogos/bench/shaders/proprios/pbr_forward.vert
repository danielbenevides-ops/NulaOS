#version 450
layout(location=0) in vec3 inPos; layout(location=1) in vec3 inNormal; layout(location=2) in vec4 inTangent; layout(location=3) in vec2 inUV;
layout(set=0,binding=0) uniform Camera { mat4 viewProj; mat4 view; vec4 camPos; mat4 lightViewProj[4]; } cam;
layout(push_constant) uniform PC { mat4 model; mat4 normalMat; } pc;
layout(location=0) out vec3 vWorld; layout(location=1) out vec3 vN; layout(location=2) out vec4 vT; layout(location=3) out vec2 vUV; layout(location=4) out vec4 vShadow[4];
void main(){ vec4 w = pc.model*vec4(inPos,1); vWorld=w.xyz; vN=normalize(mat3(pc.normalMat)*inNormal); vT=vec4(normalize(mat3(pc.model)*inTangent.xyz),inTangent.w); vUV=inUV;
 for(int i=0;i<4;i++) vShadow[i]=cam.lightViewProj[i]*w; gl_Position=cam.viewProj*w; }
