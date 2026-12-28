// runs GL Transitions shaders: used by the preview, the transition picker, and the export
const GLT = (() => {
  const canvas = document.createElement('canvas');
  const gl = canvas.getContext('webgl', { preserveDrawingBuffer: true, premultipliedAlpha: false });
  const programs = new Map(), textures = [];
  const get = (name) => GL_TRANSITIONS.find((t) => t.name === name);

  const shader = (type, src) => {
    const s = gl.createShader(type);
    gl.shaderSource(s, src); gl.compileShader(s);
    if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s));
    return s;
  };
  function program(t) {
    if (programs.has(t.name)) return programs.get(t.name);
    const p = gl.createProgram();
    gl.attachShader(p, shader(gl.VERTEX_SHADER, 'attribute vec2 a; varying vec2 _uv; void main(){ _uv = a * 0.5 + 0.5; gl_Position = vec4(a, 0.0, 1.0); }'));
    gl.attachShader(p, shader(gl.FRAGMENT_SHADER, `#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
varying vec2 _uv; uniform sampler2D _from, _to; uniform float progress, ratio;
vec4 getFromColor(vec2 uv){ return texture2D(_from, clamp(uv, 0.0, 1.0)); }
vec4 getToColor(vec2 uv){ return texture2D(_to, clamp(uv, 0.0, 1.0)); }
${t.glsl}
void main(){ gl_FragColor = vec4(transition(_uv).rgb, 1.0); }`));
    gl.linkProgram(p);
    if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p));
    programs.set(t.name, p);
    return p;
  }

  function texture(unit, source) {
    gl.activeTexture(gl.TEXTURE0 + unit);
    if (!textures[unit]) {
      textures[unit] = gl.createTexture();
      gl.bindTexture(gl.TEXTURE_2D, textures[unit]);
      for (const k of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, k, gl.CLAMP_TO_EDGE);
      for (const k of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(gl.TEXTURE_2D, k, gl.LINEAR);
    } else gl.bindTexture(gl.TEXTURE_2D, textures[unit]);
    gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, true);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGB, gl.RGB, gl.UNSIGNED_BYTE, source);
  }

  function draw(name, from, to, progress, W, H) {
    const t = get(name);
    if (!t || !gl) return null;
    if (canvas.width !== W || canvas.height !== H) { canvas.width = W; canvas.height = H; }
    const p = program(t);
    gl.viewport(0, 0, W, H);
    gl.useProgram(p);
    const buf = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, buf);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STREAM_DRAW);
    const a = gl.getAttribLocation(p, 'a');
    gl.enableVertexAttribArray(a);
    gl.vertexAttribPointer(a, 2, gl.FLOAT, false, 0, 0);
    texture(0, from); texture(1, to);
    const loc = (k) => gl.getUniformLocation(p, k);
    gl.uniform1i(loc('_from'), 0); gl.uniform1i(loc('_to'), 1);
    gl.uniform1f(loc('progress'), progress); gl.uniform1f(loc('ratio'), W / H);
    for (const [k, v] of Object.entries(t.params)) {
      const type = t.types[k], l = loc(k);
      if (l === null) continue;
      if (type === 'int' || type === 'bool') gl.uniform1i(l, +v);
      else if (type === 'float') gl.uniform1f(l, v);
      else if (type === 'ivec2') gl.uniform2iv(l, v);
      else if (type?.startsWith('vec')) gl['uniform' + type.slice(-1) + 'fv'](l, v);
    }
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.deleteBuffer(buf);
    return canvas;
  }

  const image = async (url) => { const i = new Image(); i.src = url; await i.decode(); return i; };
  return { draw, get, image, check: (name) => { program(get(name)); } };
})();

// called by the export engine: one transition frame from two images
window.glFrame = async (name, fromUrl, toUrl, progress) => {
  const [a, b] = await Promise.all([GLT.image(fromUrl), GLT.image(toUrl)]);
  const out = GLT.draw(name, a, b, progress, b.width, b.height);
  if (!out) throw new Error(_t("This computer can't run 3D transitions (WebGL is off). Switch to a basic transition."));
  return out.toDataURL('image/png');
};
