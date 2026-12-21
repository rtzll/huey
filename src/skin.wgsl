fn hash(p:vec2f)->f32{
    var a=fract(vec3f(p.xyx)*.1031);
    a+=dot(a,a.yzx+33.33);
    return fract((a.x+a.y)*a.z);
}
fn noise(p:vec2f)->f32{
    let f=fract(p);
    let s=f*f*(3.-2.*f);
    let a=floor(p);
    return mix(mix(hash(a),hash(a+vec2f(1,0)),s.x),mix(hash(a+vec2f(0,1)),hash(a+1.),s.x),s.y);
}
fn wheel(h:f32)->vec3f{
    return saturate(abs(fract(h+vec3f(0,2./3.,1./3.))*6.-3.)-1.);
}
// Keep melanin bars, the white lateral stripe, toe tips and scale highlights.
// Only the chromatic layers of skin participate in the traveling change.
fn pigment(c:vec3f,dye:vec4f)->vec3f{
    if dye.a<0.5 {return c;}
    let v=max(dye.r,max(dye.g,dye.b));
    let chroma=v-min(dye.r,min(dye.g,dye.b));
    let d=max(chroma,0.0001);
    var hue=(dye.g-dye.b)/d;
    if v==dye.g {hue=2.+(dye.b-dye.r)/d;}
    if v==dye.b {hue=4.+(dye.r-dye.g)/d;}
    hue=select(0.58,hue/6.,chroma>0.065);
    let sat=chroma/max(.08,v);
    let bars=smoothstep(-.17,.23,c.b-c.r);
    let warm=fall(.1,.34,abs(fract(hue/6.+.5)-.5));
    let l=dot(c,vec3f(.252,.625,.123));
    let scale=max(c.g,max(c.r,c.b));
    let secondary=mix(-.122,.095,warm);
    let tint=wheel(hue+mix(.006,secondary,bars)+.05*(.56-l));
    let value=mix(.25,1.05,sqrt(v))*(.2*l+.91*scale);
    let pearl=mix(vec3f(.82,.94,1.),vec3f(1.,.96,.89),c.r);
    let albedo=mix(pearl,tint,.24+.69*sat);
    let highlight=smoothstep(.55,1.,min(c.r,min(c.g,c.b)));
    let sheen=vec3f(.86,.95,1.)*pow(scale,6.)*(.06+.21*(1.-v));
    // Ochre, pale lateral scales, lips and dorsal spines keep their own
    // reflective pigments even when the neighboring skin is deeply saturated.
    let ochre=smoothstep(.03,.235,c.r-c.g);
    let stripe=smoothstep(.48,.84,min(c.r,min(c.g,c.b))+.08);
    let pale=smoothstep(.23,.72,min(c.r,c.b))*smoothstep(-.19,.07,c.r-c.g);
    let belly=smoothstep(-.102,.045,c.r-c.g)*smoothstep(.07,.24,c.r-c.b);
    let natural=max(.81*belly,max(.83*ochre,max(.88*stripe,.8*pale)));
    let outColor=mix(albedo*value+sheen, c*.87+albedo*.13,natural);
    let coat=mix(outColor,c,highlight*.89);
    if u.screen.w>3.5 && distance(dye.rgb,vec3f(144,213,51)/255.)<.001 {
        // Keep some of the original dark bars and ochre in the sunlit lime coat.
        let green=saturate(3.*(c.g-c.b));
        let sunlight=mix(c,vec3f(1.04*c.r+.05*c.g,1.06*c.g,.60*c.b),green);
        return mix(coat,sunlight,.59);
    }
    return coat;
}
fn colorAt(c:vec3f,p:vec2f)->vec3f{
    let progress=u.shot.w;
    if progress>=1. {return pigment(c,u.after);}
    if progress<=0. {return pigment(c,u.before);}
    let flecks=.063*noise(p/57.)+.044*noise(p/8.);
    let wave=distance(p*vec2f(1.,.69),vec2f(1508,274))/1590.+flecks;
    let front=progress*1.35-.13;
    return mix(pigment(c,u.before),pigment(c,u.after),smoothstep(wave-.105,wave+.105,front));
}
fn iris(p:vec2f,base:vec3f,lod:f32)->vec3f{
    // Project the spherical turret into its rotating local basis. The corneal
    // reflection stays tied to the studio light while the aperture moves.
    let v=(p-vec2f(1539,170))/71.;
    let normal=vec3f(v,sqrt(saturate(1.-dot(v,v))));
    let aim=u.gaze.xy*.535;
    let z=vec3f(aim,sqrt(saturate(1.-dot(aim,aim))));
    let x=normalize(cross(vec3f(0,1,0),z));
    let y=cross(z,x);
    let q=vec2f(dot(x,normal),dot(y,normal));
    let r=length(q);
    let uv=(vec2f(1539,170)+71.*q)/DIM;
    var eye=textureSampleLevel(skin,filt,uv,lod-.25).rgb;
    let lid=textureSampleLevel(skin,filt,(vec2f(1539,170)+71.*normalize(q+0.001)*(.5+.44*r))/DIM,lod).rgb;
    let irisMask=fall(.33,.51,r);
    eye=mix(colorAt(eye,p),eye,.28+.72*irisMask);
    // Fused eyelids close inward from the rim around the round aperture.
    let a=vec2f(q.x,q.y/(1.012-u.gaze.w));
    let opening=fall(.226,.266,length(a)+.32*u.gaze.w);
    let pupil=vec3f(.043,.029,.025)+vec3f(.045,.065,.09)*fall(-.1,.04,q.y);
    eye=mix(eye,mix(colorAt(lid,p),pupil,opening),fall(.245,.30,r));
    let glow=bell(length((q-vec2f(-.055,-.086)+aim*.06)*vec2f(8,15)));
    let glint=bell(length(q-vec2f(.106,.066))*32.);
    eye+=opening*(glow*.92+glint*.65);
    eye*=.82+.24*normal.z-.10*normal.y;
    return mix(base,eye,fall(.76,.994,length(v)));
}
fn skinColor(p:vec2f,lod:f32)->vec4f{
    let tex=textureSampleLevel(skin,filt,p/DIM,lod);
    let c=tex.rgb/max(tex.a,.001);
    var painted=colorAt(c,p);
    if u.dream.w>0. {
        let pulse=bell((p.x/1774.+.38-1.76*u.dream.w)*4.6);
        painted=mix(painted,pigment(c,vec4f(u.dream.rgb,1.)),.34*pulse);
    }
    painted+=u.reaction.w*painted*(vec3f(.28,.18,.04)*(1.-painted));
    if distance(p,vec2f(1539,170))<72. {painted=iris(p,painted,lod);}
    return vec4f(painted,tex.a);
}
fn mouth(uv:vec2f)->vec3f{
    let y=uv.y+.016*sin(uv.x*38.);
    let gums=bell((y-.9)*10.)+.65*bell((y-.103)*14.);
    let edge=smoothstep(.15,.98,uv.x);
    let crease=.065*noise(uv*vec2f(34.,7.));
    let wet=bell((y-.86)*47.)*smoothstep(.20,.80,noise(uv*vec2f(16.,4.)));
    return vec3f(.14,.02,.026)+vec3f(.33,.077,.113)*edge+vec3f(.54,.273,.24)*gums+wet*.38+crease;
}
fn muscle(p:vec2f,v:vec4f)->vec3f{
    let angle=(v.y-.5)*PI;
    let t=1.-(1.-v.x)*(1.-v.x);
    let broadside=vec2f(-v.w,v.z);
    let dist=distance(p,u.shot.xy)*526./u.body.z;
    let tip=bell(dist/17.);
    let grain=noise(vec2f(t*12.,v.y*46.));
    let striation=noise(vec2f(t*27.,v.y*114.));
    let end=smoothstep(.935,1.,t);
    let n=normalize(vec3f(broadside*sin(angle)+v.zw*end*end,cos(angle))+vec3f(.04*grain,-.05*striation,.01));
    let light=normalize(vec3f(-.26,-.78,.74));
    let halfV=normalize(light+vec3f(0,0,1));
    let diffuse=saturate(dot(n,light));
    let gloss=pow(saturate(dot(n,halfV)),55.);
    let groove=bell((v.y-.54)*25.);
    var c=mix(vec3f(.39,.066,.132),vec3f(1.,.48,.46),.18+.68*diffuse+.10*grain);
    c+=vec3f(.09,.04,.05)*(striation-.45)-.066*groove;
    c+=vec3f(1.,.78,.73)*(.46*gloss+.15*bell((v.y-.83)*28.))*(.55+.50*grain);
    let depth=smoothstep(.01,.20,t);
    c=mix(vec3f(.32,.058,.094),c,depth);
    c+=.28*bell((v.y-.36)*42.)*(.25+.75*striation)*depth;
    // A bead of the captured pigment clings to the adhesive end on the way home.
    let caught=smoothstep(.298,.358,u.body.w)*smoothstep(.83,.96,t)*select(1.,0.,u.ground.w>0.);
    let wet=u.after.rgb*(.54+.61*diffuse)+.55*gloss;
    return mix(c,wet,caught*(.9+.1*tip));
}
