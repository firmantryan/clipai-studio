// ClipAI's own effect transitions (punchy style): zoom punch, whip, flash, RGB, light leak, blur.
GL_TRANSITIONS.unshift(...[
  ['fx_blurcut', _t("Soft blur"), `vec4 transition(vec2 uv){ float p=progress; float s=sin(p*3.14159); float r=s*.04; vec4 a=vec4(0.), b=vec4(0.);
    for(int i=0;i<16;i++){ float ang=float(i)*2.39996; float rr=sqrt(float(i)/16.)*r; vec2 o=vec2(cos(ang),sin(ang))*rr*vec2(1./ratio,1.); a+=getFromColor(uv+o); b+=getToColor(uv+o); }
    vec4 c=mix(a/16.,b/16.,smoothstep(.42,.58,p)); return vec4(c.rgb*(1.+s*.08),1.); }`],
  ['fx_punch', _t("Zoom punch"), `vec4 transition(vec2 uv){ float p=progress; float s=p<.5?p*2.:(1.-p)*2.; vec2 c=vec2(.5); vec2 sh=vec2(sin(p*90.),cos(p*77.))*.012*s; vec2 d=uv-c; vec4 acc=vec4(0.);
    float z = p<.5 ? 1.-p*.7 : .65+.35*p;
    for(int i=0;i<10;i++){ float k=1.-s*.2*float(i)/9.; vec2 q=c+d*k*z+sh; acc+= p<.5?getFromColor(q):getToColor(q); }
    return acc/10.; }`],
  ['fx_whip', _t("Fast whip"), `vec4 transition(vec2 uv){ float p=progress; float e=p*p*(3.-2.*p); float bl=sin(p*3.14159)*.16; vec4 acc=vec4(0.);
    for(int i=0;i<14;i++){ float o=(float(i)/13.-.5)*bl; float x=uv.x+e+o; acc+= x<1.?getFromColor(vec2(x,uv.y)):getToColor(vec2(x-1.,uv.y)); }
    return acc/14.; }`],
  ['fx_flash', _t("White flash"), `vec4 transition(vec2 uv){ float p=progress; vec4 a=getFromColor(uv), b=getToColor(uv); vec4 m=mix(a,b,smoothstep(.42,.58,p)); float f=exp(-pow((p-.5)*6.,2.));
    return vec4(mix(m.rgb+(a.rgb+b.rgb)*.3*f, vec3(1.), f*.85),1.); }`],
  ['fx_rgb', 'Glitch RGB', `float rnd(vec2 c){return fract(sin(dot(c,vec2(12.9898,78.233)))*43758.5453);}
    vec4 col(vec2 q,bool to){ return to?getToColor(q):getFromColor(q); }
    vec4 transition(vec2 uv){ float p=progress; float s=sin(p*3.14159); float row=floor(uv.y*24.); float j=(rnd(vec2(row,floor(p*14.)))-.5)*.16*s*step(.55,rnd(vec2(row*1.7,floor(p*10.))));
    vec2 q=vec2(uv.x+j,uv.y); float sh=.03*s; bool to=p>.5; return vec4(col(q+vec2(sh,0.),to).r, col(q,to).g, col(q-vec2(sh,0.),to).b, 1.); }`],
  ['fx_leak', _t("Warm light leak"), `vec4 transition(vec2 uv){ float p=progress; vec4 m=mix(getFromColor(uv),getToColor(uv),smoothstep(.25,.75,p)); float f=sin(p*3.14159);
    vec2 c=vec2(.15+.7*p,.3); float d=length((uv-c)*vec2(ratio,1.)); vec3 lk=vec3(1.,.55,.2)*exp(-d*d*3.)*f*1.2+vec3(1.,.85,.6)*f*.25;
    return vec4(1.-(1.-m.rgb)*(1.-clamp(lk,0.,1.)),1.); }`],
  ['fx_spin', _t("Spin blur"), `vec4 transition(vec2 uv){ float p=progress; float s=sin(p*3.14159); vec2 c=vec2(.5); vec4 acc=vec4(0.);
    for(int i=0;i<10;i++){ float a=(p<.5?p:p-1.)*1.3+s*.1*float(i)/9.; vec2 d=(uv-c)*vec2(ratio,1.); d=mat2(cos(a),-sin(a),sin(a),cos(a))*d; d/=(1.+s*.5); vec2 q=c+d/vec2(ratio,1.); acc+= p<.5?getFromColor(q):getToColor(q); }
    return acc/10.; }`],
  ['fx_shake', _t("Shake"), `vec4 transition(vec2 uv){ float p=progress; float s=sin(p*3.14159); vec2 o=vec2(sin(p*120.),cos(p*97.))*.02*s; vec2 q=(uv-.5)*(1.-.06*s)+.5+o; float ca=.01*s; bool to=p>.5;
    vec4 a= to?getToColor(q):getFromColor(q); float r=(to?getToColor(q+vec2(ca,0.)):getFromColor(q+vec2(ca,0.))).r; float b=(to?getToColor(q-vec2(ca,0.)):getFromColor(q-vec2(ca,0.))).b; return vec4(r,a.g,b,1.); }`],
].map(([name, label, glsl]) => ({ name, label, group: _t("ClipAI Signature"), glsl, params: {}, types: {}, author: 'ClipAI', license: 'MIT' })));
