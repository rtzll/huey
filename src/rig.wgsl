// Orthographic camera, image-space landmarks on a 1774 x 887 skin.
// Positions outside the rig are in logical points, independent of Retina scale.
struct Uniforms {
    screen: vec4f, // width, height, linear target, studio
    stage: vec4f,  // offset, scale, time
    body: vec4f,   // origin, width, time since strike
    gaze: vec4f,   // direction, neck pitch, blink closure
    pose: vec4f,   // forward thrust, jaw opening, gulp, breath
    shot: vec4f,   // target, reach, color progress
    before: vec4f,
    after: vec4f,
    drops: array<vec4f, 5>,
    stance: vec4f, // carried weight, pendulum angle, landing compression, sleep
    reaction: vec4f, // crouch, wake, tail tickle, petting
    ground: vec4f, // shadow offset, tail settling, tongue peek
    turn: vec4f, // facing, tuck, follow-through, dreaming toes
    dream: vec4f, // remembered pigment and wave phase
}
@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var skin: texture_2d<f32>;
@group(0) @binding(2) var filt: sampler;
const DIM = vec2f(1774,887);
const PI = 3.14159265;
const QUAD = array<vec2f,6>(vec2f(0,0),vec2f(1,0),vec2f(0,1),vec2f(0,1),vec2f(1,0),vec2f(1,1));

struct V {
    @builtin(position) pos: vec4f,
    @location(0) p: vec2f,
    @location(1) data: vec4f,
    @location(2) @interpolate(flat) part:u32,
}
fn rot(p:vec2f, a:f32)->vec2f {return vec2f(p.x*cos(a)-p.y*sin(a),p.x*sin(a)+p.y*cos(a));}
fn bell(x:f32)->f32{return exp(-x*x);}
fn fall(a:f32,b:f32,x:f32)->f32{return 1.-smoothstep(a,b,x);}
fn lip(x:f32)->f32{
    return 251.+61.*bell((x-1380.)/119.)+7.*bell((x-1550.)/86.);
}
// Four leg chains share the torso mesh. The distal weights follow the
// negative spaces between the feet so that the toes stay rigid on landing.
fn stance(p:vec2f,a:vec2f)->vec2f {
    let lift=u.stance.x;
    let swing=u.stance.y;
    let settle=u.stance.z;
    let sleep=u.stance.w;
    let t=u.stage.w;
    let tail=fall(330.,485.,p.x);
    let front=smoothstep(858.,1010.,p.x);
    let farHind=smoothstep(592.,644.,p.x-0.18*(p.y-680.));
    let farFore=smoothstep(1172.,1244.,p.x-.47*(p.y-602.));
    let far=mix(farHind,farFore,front);
    let ankle=mix(mix(vec2f(458,751),vec2f(683,722),far),
                  mix(vec2f(1117,749),vec2f(1390,722),far),front);
    let knee=mix(mix(vec2f(585,507),vec2f(701,578),far),
                 mix(vec2f(1102,506),vec2f(1280,517),far),front);
    let shin=smoothstep(knee.y-62.,knee.y+78.,p.y)*(1.-tail);
    let foot=smoothstep(ankle.y-47.,ankle.y+27.,p.y)*(1.-tail);
    let phase=front*1.93+far*2.7;
    let drift=.086*sin(t*5.9+phase)+.035*sin(t*8.1+phase);
    let relax=mix(mix(-.29,.032,far),mix(.022,.24,far),front);
    let angle=lift*(relax+drift+swing*(1.-.3*far));
    // Fold at the ankle first, then swing the entire lower leg under the knee.
    var b=a;
    b+=foot*front*(1.-far)*(rot(p-ankle,-.26*u.turn.w)-(p-ankle));
    b+=foot*(rot(p-ankle,lift*(.63+.13*sin(t*6.4+phase)-.4*relax))-(p-ankle));
    b+=shin*(rot(b-knee,angle)-(b-knee));
    b.y+=lift*(79.*shin-59.);
    // The spine rocks about the grip. The curled tail lags behind the hand.
    b=vec2f(850,309)+rot(b-vec2f(850,309),lift*(.035*sin(4.2*t)-.39*swing));
    b.y+=tail*lift*(51.+18.*sin(4.2*t)-195.*swing);
    // Only a turn shifts weight between diagonal pairs.
    let stepWeight=mix(u.turn.z,u.turn.y,abs(front-far));
    b.y-=shin*stepWeight*(43.-far*13.);
    b.x+=shin*stepWeight*mix(-23.,31.,front);
    // The shoulders rise slightly ahead of the hips as the legs unfold.
    b.y-=u.reaction.y*24.*smoothstep(592.,1172.,p.x)*fall(345.,720.,p.y);
    b.y-=u.reaction.w*31.*bell((p.x-868.)/409.)*fall(320.,628.,p.y);
    // The tip winds further than the base and lifts clear of the ground.
    let curl=u.reaction.z+.42*u.ground.z+u.turn.y;
    let coil=vec2f(194.,582.);
    let wind=fall(210.,430.,length(p-coil))*tail*curl;
    b+=wind*(rot(p-coil,-.43)*.91-(p-coil)-vec2f(0.,36.));
    // Legs fold out beneath the resting rib cage, keeping each foot planted.
    let load=162.*sleep+81.*settle+83.*u.reaction.x;
    let back=smoothstep(190.,610.,p.x);
    let bend=bell((p.y-571.)/129.)*(1.-tail);
    b.y+=load*back*fall(345.,784.,p.y);
    b.x+=load*bend*mix(.24,-.26,front);
    return b;
}
fn joint(p:vec2f,lower:f32)->vec2f {
    let head=smoothstep(1040.,1375.,p.x)*fall(420.,645.,p.y);
    let pivot=vec2f(1390,lip(1390.));
    let jaw=lower*smoothstep(1380.,1490.,p.x)*fall(330.,560.,p.y);
    var a=pivot+rot(p-pivot,0.245*jaw*u.pose.y);
    // Expand the gular pouch from snout towards chest on swallowing.
    let throat=bell((p.x-(1520.-saturate((u.body.w-.49)*3.)*190.))/135.)*smoothstep(288.,410.,p.y)*fall(446.,592.,p.y);
    a.y+=throat*(u.pose.z*62.+u.pose.w*5.);
    let ribs=bell((p.x-842.)/346.)*fall(562.,690.,p.y);
    a.y+=ribs*(p.y-332.)*0.036*u.pose.w;
    let neck=vec2f(1210.,349.);
    a=neck+rot(a-neck,head*(u.gaze.z-0.09*u.pose.y));
    a+=head*vec2f(u.pose.x*1774.,-5.*u.pose.w-12.*u.pose.y);
    var b=stance(p,a);
    // Pivot over planted feet with the head tucked and the tail held close.
    b.x=887.+u.turn.x*(b.x-887.)*(1.-.27*u.turn.y);
    b.y+=u.turn.y*(head*54.-32.*fall(250.,580.,p.y));
    return u.body.xy+b*(u.body.z/1774.);
}
fn tongue(q:vec2f)->vec4f {
    let root=mix(joint(vec2f(1555,lip(1555.)),0.),joint(vec2f(1555,lip(1555.)),1.),0.5);
    let peek=u.ground.w;
    let travel=select(u.shot.z,peek,peek>0.);
    let axis=vec2f(u.turn.x,1.);
    let delta=select((u.shot.xy-root)*axis*travel,rot(vec2f(.19,.035)*u.body.z*peek,u.gaze.z),peek>0.);
    let len=max(length(delta),0.01);
    // Pack vertices near the contact pad, even on a wide desktop.
    let t=1.-(1.-q.x)*(1.-q.x);
    let width=u.body.z/526.;
    // A continuous curve, with the tangents controlling launch and recoil.
    let bow=min(len*.33,64.*width)*(0.24+0.69*smoothstep(.35,.47,u.body.w));
    let bend=vec2f(max(-delta.x,0.)*.29+abs(delta.y)*.085,bow);
    // Leave the mouth along its axis, then arc towards the sample.
    let behind=smoothstep(-.1,.36,-delta.x/len);
    let lead=rot(vec2f(min(len*.65,85.*width)*travel,0),u.gaze.z);
    let tangent0=lead*3.;
    // A target behind the shoulder routes the tongue around the snout.
    let tangent1=delta-3.1*bend+behind*vec2f(-130.,select(330.,-330.,delta.y>0.))*width*travel;
    let center=root+axis*(delta*t*t*(3.-2.*t)+tangent0*t*(1.-t)*(1.-t)-tangent1*t*t*(1.-t));
    let tangent=normalize(delta*(6.*t*(1.-t))+tangent0*(1.-4.*t+3.*t*t)+tangent1*(3.*t*t-2.*t)+vec2f(.001));
    let side=vec2f(-tangent.y,tangent.x);
    let end=length(center-root-axis*delta)/width;
    let touch=smoothstep(.27,.296,u.body.w)*fall(.355,.39,u.body.w);
    let pad=bell((end-10.)/13.);
    let radius=(4.6+2.7*bell(t*6.)-1.3*t+pad*(7.2+2.9*touch))*sqrt(saturate(1.-pow(max(0.,1.-end/11.),2.)))*width*smoothstep(0.,0.31,travel)*mix(.38,1.,smoothstep(0.,.09,t));
    let a=(q.y-.5)*PI;
    return vec4f(center+axis*side*radius*sin(a),axis*tangent);
}
@vertex fn vs(@builtin(vertex_index) id:u32,@builtin(instance_index) part:u32)->V {
    let cell=id/6u;
    let q=QUAD[id%6u];
    var p=vec2f(0);
    var data=vec4f(q,0,0);
    switch part {
        case 0u:{p=(q*u.screen.xy-u.stage.xy)/u.stage.z;}
        case 1u:{p=u.body.xy+(q*vec2f(1.30,.26)-vec2f(.15,-.31))*u.body.z;}
        case 2u:{
            let f=(f32(cell%48u)+q.x)/48.;
            let y=(f32(cell/48u)+q.y)/12.;
            // Tuck the far corner of the mouth behind each lip, leaving air
            // between the tips of the jaws. This rim is nearly round in profile.
            let recess=106.*sin(y*PI)*u.pose.y;
            let x=mix(1385.,1746.-recess,f);
            let edge=vec2f(x,lip(x));
            p=mix(joint(edge,0.),joint(edge,1.),y);
            data=vec4f(f,y,0,0);
        }
        case 3u,4u:{
            let uv=(vec2f(f32(cell%128u),f32(cell/128u))+q)/vec2f(128,32);
            let x=uv.x*1774.;
            let seam=lip(x);
            let y=select(uv.y*seam,mix(seam,887.,uv.y),part==4u);
            p=joint(vec2f(x,y),f32(part-3u));
            data=vec4f(x,y,0,0);
        }
        default:{
            let uv=(vec2f(f32(cell%144u),f32(cell/144u))+q)/vec2f(144,12);
            let tip=tongue(uv);
            p=tip.xy;
            data=vec4f(uv,tip.zw);
        }
    }
    let screenPos=select(p,p+u.ground.xy,part==1u);
    let ndc=(screenPos*u.stage.z+u.stage.xy)/u.screen.xy*vec2f(2,-2)+vec2f(-1,1);
    return V(vec4f(ndc,0,1),p,data,part);
}
