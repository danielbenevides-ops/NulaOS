#version 450
layout(location=0) in vec3 inPos; layout(location=1) in vec3 inN; layout(location=2) in vec2 inUV; layout(location=3) in uvec4 inJoints; layout(location=4) in vec4 inW;
layout(set=0,binding=0) readonly buffer Joints { mat4 j[]; } joints; layout(set=0,binding=1) uniform Cam { mat4 viewProj; mat4 prevViewProj; } cam;
layout(push_constant) uniform PC { mat4 model; uint jointBase; uint prevJointBase; } pc;
layout(location=0) out vec3 vN; layout(location=1) out vec2 vUV; layout(location=2) out vec4 vCur; layout(location=3) out vec4 vPrev;
void main(){ mat4 s=mat4(0), ps=mat4(0); for(int i=0;i<4;i++){ s+=joints.j[pc.jointBase+inJoints[i]]*inW[i]; ps+=joints.j[pc.prevJointBase+inJoints[i]]*inW[i]; }
 vec4 w=pc.model*s*vec4(inPos,1); vec4 pw=pc.model*ps*vec4(inPos,1); vN=normalize(mat3(pc.model*s)*inN); vUV=inUV; vCur=cam.viewProj*w; vPrev=cam.prevViewProj*pw; gl_Position=vCur; }
