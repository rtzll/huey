fn bead(p:vec2f,col:vec3f)->vec3f{
    let n=vec3f(p,sqrt(saturate(1.-dot(p,p))));
    let light=normalize(vec3f(-.51,-.82,.38));
    let lambert=dot(n,light);
    let rim=pow(1.-n.z,3.);
    let b=vec3f(.97,.94,.85);
    let base=(.57+.52*lambert)*col+.22*col*col;
    let transmission=bell(length((p-vec2f(.28,.62))*vec2f(1.7,3.8)));
    let spot=rot(p+vec2f(.37,.47),-.55);
    let key=bell(length(spot*vec2f(4.2,9.)));
    let kick=bell(length((p+vec2f(.64,.22))*20.));
    return base+.17*rim*b+(.16+col*.57)*transmission+(.84*key+.56*kick)+.22*pow(max(0.,lambert),9.);
}
fn studio(p:vec2f)->vec3f{
    if u.screen.w>3.5 {return glasshouse(p);}
    let uv=p/select(vec2f(960,540),u.screen.xy,u.screen.w>1.5);
    let paper=mix(vec3f(.983,.966,.919),vec3f(.84,.826,.76),uv.x*.54+.2*uv.y);
    var c=paper+.057*bell((uv.y-.66)*4.)+.016*(hash(floor(p*2.))-.5);
    if u.screen.w<.5 {return c;}
    for(var i=0u;i<5u;i++){
        let d=u.drops[i];
        let contact=1.-smoothstep(.0,1.,distance(u.shot.xy,d.xy));
        let squash=contact*bell((u.body.w-.31)*22.);
        let r=d.z*(1.-squash*.135);
        let q=(p-d.xy)/r;
        let dist=length(q);
        let ink=u32(d.w);
        let rgb=vec3f(f32(ink>>16u),f32((ink>>8u)&255u),f32(ink&255u))/255.;
        c*=1.-.145*bell(length((q-vec2f(.21,.41))*.96));
        c*=1.-.22*bell(length((q-vec2f(.03,.23))*1.16));
        if dist<1.035 {c=mix(c,bead(q,rgb),fall(.987,1.013,dist));}
    }
    return c;
}
fn contactShadow(p:vec2f)->vec4f{
    var q=(p-u.body.xy)/u.body.z;
    q.x=.5+(q.x-.5)*u.turn.x/(1.-.27*u.turn.y);
    let soft=bell((q.x-.444)/.432)*bell((q.y-.453)/.048);
    let toes=bell((q.x-.299)/.071)*bell((q.y-.464)/.012)+bell((q.x-.671)/.066)*bell((q.y-.461)/.014);
    let far=bell((q.x-.403)/.078)*bell((q.y-.432)/.009)+bell((q.x-.813)/.071)*bell((q.y-.429)/.011);
    let tail=bell((q.x-.108)/.067)*bell((q.y-.443)/.012);
    let sleep=u.stance.w;
    let lift=u.stance.x;
    let pressed=bell((q.x-.55)/.30)*bell((q.y-.433)/.023)*sleep;
    let chin=bell((q.x-.856)/.106)*bell((q.y-.427)/.024)*sleep;
    let shadow=.245*soft+.45*(toes+tail)+.35*far+.32*pressed+.24*chin;
    if u.screen.w>3.5 {
        let castShadow=bell((q.x-.69)/.39)*bell((q.y-.467)/.018);
        let contact=.56*(toes+tail)+.42*far+.37*pressed+.29*chin;
        return vec4f(.18,.083,.012,(.25*soft+.29*castShadow+contact)*(1.-lift));
    }
    return vec4f(.115,.093,.058,mix(shadow,.075*soft,lift));
}
@fragment fn fs(v:V)->@location(0) vec4f{
    let lod=max(0.,log2(max(length(dpdx(v.data.xy)),length(dpdy(v.data.xy))))-.32);
    var c=vec4f(0);
    switch v.part{
        case 0u:{c=vec4f(studio(v.p),1.);}
        case 1u:{c=contactShadow(v.p);}
        case 2u:{c=vec4f(mouth(v.data.xy),1.);}
        case 3u,4u:{c=skinColor(v.data.xy,lod);}
        default:{
            let root=smoothstep(.0,.061,v.data.x);
            let coverage=smoothstep(.0,.072,min(v.data.y,1.-v.data.y));
            c=vec4f(muscle(v.p,v.data),root*coverage);
        }
    }
    let srgb=saturate(c.rgb);
    let linear=select(srgb/12.92,pow((srgb+.055)/1.055,vec3f(2.4)),srgb>vec3f(.04045));
    return vec4f(select(srgb,linear,u.screen.z>.5)*c.a,c.a);
}
