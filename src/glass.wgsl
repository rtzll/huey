@group(0) @binding(3) var plate: texture_2d<f32>;

// Crop the stone independently on phones. Fade between the two sides of
// the greenhouse in the out-of-focus area to keep the condensation round.
fn daylight(uv:vec2f)->vec3f {
    let aspect=u.screen.x/(1.6*u.screen.y);
    let full=textureSampleLevel(plate,filt,uv,0.).rgb;
    if aspect>.76 {return full;}
    let span=max(.4,aspect);
    let left=vec2f(.012+uv.x*span,uv.y);
    let right=vec2f(1.-(1.-uv.x)*span,uv.y);
    let a=textureSampleLevel(plate,filt,left,0.).rgb;
    let b=textureSampleLevel(plate,filt,right,0.).rgb;
    let stone=textureSampleLevel(plate,filt,vec2f(.5+(uv.x-.5)*span,uv.y),0.).rgb;
    let room=mix(a,b,smoothstep(.12,.77,uv.x));
    let portrait=mix(room,stone,smoothstep(.67,.703,uv.y));
    return mix(portrait,full,smoothstep(.45,.76,aspect));
}

fn gleam(p:vec2f)->f32 {
    let a=abs(rot(p,-.12));
    let b=abs(rot(p,.61));
    return .69*bell(length(p)*16.)+.21*bell(length(p)*5.)
        +.94*exp(-min(a.x,a.y)*82.-max(a.x,a.y)*4.)
        +.52*exp(-min(b.x,b.y)*87.-max(b.x,b.y)*6.);
}

// A shallow, asymmetric lens. A second reflection just inside the rim and
// the inverted window image give the brightly lit base a sense of depth.
fn lens(q:vec2f,r:f32,d:vec4f,ink:vec3f)->vec3f {
    let z=sqrt(saturate(1.-r*r));
    let ray=d.xy-d.z*q*(1.9+3.1*(1.-z));
    let room=daylight(ray/u.screen.xy);
    let dye=pow(ink,vec3f(1.32));
    let path=saturate(.6+.17*q.x+.52*q.y);
    let fire=bell(length((q-vec2f(.28,.78))*vec2f(1.36,2.4)));
    let shade=smoothstep(-.81,.05,q.y+.22*q.x);
    var c=mix(.39*dye,1.04*dye,shade)+.08*room*path;
    c+=.11*dye*step(.01,q.y+.21*q.x);
    c+=vec3f(-.03,.22,.07)*ink.b*path*path;
    c+=vec3f(.04,.04,-.10)*ink.g;
    let ridge=.028*sin(11.*q.x+5.*q.y)+.018*cos(7.*q.y);
    let wall=r+ridge;
    let bounce=bell((wall-.90)*17.);
    c+=mix(dye*.46,room*.94,path)*fire;
    let rim=bell((wall-.847)*22.);
    let side=bell(q.y*1.9);
    c*=1.-(.37+.49*side)*rim;
    c=mix(c,room*.46+dye*.51,smoothstep(.909,.991,r));
    c+=bounce*(room*.51-dye*.31)*saturate(-q.y+.12);
    c-=.39*bell((wall-.924)*32.)*saturate(q.y*3.);
    c+=.14*bell((wall-.98)*38.)*saturate(-q.y*2.);
    c+=.36*bell((r-.978)*84.)+.53*bell((wall-.817)*89.)*saturate(-q.y+.16);
    c+=.35*bell((r-.93)*49.)*saturate(-q.y+.2);
    c-=.39*bell((r-.776)*27.)*side*side;

    // Roof panes, a sharp mullion break and a pinprick of reflected sun.
    let window=rot(q+vec2f(.48,.55),.62);
    let panel=fall(.145,.168,abs(window.x))*fall(.06,.081,abs(window.y+.6*window.x*window.x));
    c+=panel*(.62+.43*smoothstep(.01,.025,abs(window.x-.045)));
    c+=.66*bell(length((window-vec2f(-.19,.01))*37.));
    c+=.26*bell(length(window*vec2f(4.,8.)));
    c+=.85*bell(length((q+vec2f(.19,.16))*40.));
    c+=.54*bell((r-.77)*49.)*bell((q.x-.43)*3.1)*saturate(q.y*2.);
    let grid=q*9.5+fract(d.xy*.013);
    let seed=hash(floor(grid));
    let speck=length(fract(grid)-(.16+.68*vec2f(hash(floor(grid)+8.7),hash(floor(grid)-2.5))));
    c+=smoothstep(.71,1.,seed)*bell(speck*7.5)*.77;
    return c;
}

fn glasshouse(p:vec2f)->vec3f {
    var c=daylight(p/u.screen.xy);
    for(var i=0u;i<5u;i++){
        let d=u.drops[i];
        let local=(p-d.xy)/max(1.,d.z);
        if dot(local,local)>5.76 {continue;}
        let ink=u32(d.w);
        let dye=vec3f(f32(ink>>16u),f32((ink>>8u)&255u),f32(ink&255u))/255.;
        let tilt=.175+.058*sin(f32(i)*3.9);
        let q=vec2f(local.x+tilt*local.y,local.y*(1.07+.025*f32(i%3u)));
        let r=length(q)+.018*sin(5.*q.x+f32(i))*q.y+.013*cos(6.*q.y);
        let offset=local-vec2f(.38,.57);
        c*=1.-.21*bell(length(offset*vec2f(1.24,1.02)))-.15*bell(r*1.05);
        c+=.23*dye*bell(length((local-vec2f(.48,.76))*1.76));
        let aa=.65/d.z;
        if r<1.+aa {
            c=mix(c,lens(q,r,d,dye),fall(1.-aa,1.+aa,r));
        }
        let glint=local-vec2f(.71+.04*sin(f32(i)*4.),.94+.08*cos(f32(i)*2.));
        c+=gleam(glint)*(.78+.36*dye)+.31*dye*bell(length(glint)*2.85);
        c+=(.52+.22*cos(f32(i)*2.41))*gleam(local+vec2f(.55,.72));
    }
    return c;
}
