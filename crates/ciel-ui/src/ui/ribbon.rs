//! The glowing ribbon behind each Replay card (the Android shader). Still when motion is
//! reduced or out of view.

/// The ribbon's violet half until you pick an accent, as on Android.
const VIOLET: &str = "#7b61ff";

/// The colour a ribbon takes from the accent.
pub fn tint(accent: &str) -> String {
    match accent.starts_with('#') {
        true => accent.to_owned(),
        false => VIOLET.to_owned(),
    }
}

/// Gives every `[data-ribbon]` box a canvas, tinted with the colour the attribute names.
pub const SCRIPT: &str = r#"
(() => {
  const FRAGMENT = `precision highp float;
uniform vec2 resolution;
uniform float time;
uniform vec3 C2;
const float GAIN = 0.62;
const vec2 CENTRE = vec2(-0.62, 0.24);
const float TILT = 0.6;
const float ZOOM = 1.05;
const float THETA = 2.13;
const float SHEAR = 0.963;
const float SHRINK = 0.953;
const vec2 WARP_FREQ = vec2(0.42, 2.4);
const vec2 WARP_AMP = vec2(0.13, 0.027);
const vec2 ASPECT = vec2(2.1, 0.17);
const float OFFSET = 0.36;
const float GLOW = 0.0021;
const float SOFT = 0.0019;
const float FALLOFF = 0.37;
const float PHASE = 12.0;
const float CYCLE = 0.16;
const float HUE_TRAVEL = 2.0;
const float ANGLE = -3.14159265;
const vec3 C1 = vec3(0.1843, 0.8275, 0.9490);
const vec3 BG = vec3(0.0431, 0.0392, 0.0627);

mat2 rot(float a) { float c = cos(a); float s = sin(a); return mat2(c, s, -s, c); }

void main() {
  vec2 R = resolution;
  vec2 pos = (gl_FragCoord.xy - 0.5 * R) / R.y;
  pos = rot(ANGLE) * pos;
  float t = time * 0.49 + PHASE;
  float breath = (-sin(time * 0.735) + sin(time * 0.49 + 1.0)) * 0.25 + 0.5;
  vec2 u = rot(TILT) * ((pos - CENTRE) * (ZOOM - breath * 0.085));
  mat2 fold = mat2(cos(THETA), sin(THETA), -SHEAR, cos(THETA));
  vec3 col = vec3(0.0);
  for (int n = 1; n <= 84; n++) {
    float i = float(n);
    u.x -= sin(u.y * WARP_FREQ.x + t + i * 0.007) * WARP_AMP.x;
    u.y -= sin(u.x * WARP_FREQ.y - t + i * 0.02) * WARP_AMP.y;
    u = fold * u * SHRINK;
    vec2 q = (u - vec2(OFFSET + breath * 0.1, 0.0)) * ASPECT;
    float g = GLOW / (dot(q, q) + SOFT) * (0.25 + breath * 0.4);
    float r = length(u);
    float k = sin(i * CYCLE + t * 1.2 + r * HUE_TRAVEL) * 0.5 + 0.5;
    col += g * mix(C1, C2, k) * (0.62 + 0.5 * k) * exp2(-r * FALLOFF);
  }
  vec3 x = max(col * GAIN, 0.0);
  col = (x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14);
  col = pow(clamp(col, 0.0, 1.0), vec3(0.85, 0.92, 0.98));
  col *= 1.0 - smoothstep(0.5, 1.6, length(pos)) * 0.07;
  col = BG + col * (1.0 - BG);
  gl_FragColor = vec4(clamp(col, 0.0, 1.0), 1.0);
}`;
  const VERTEX = 'attribute vec2 p; void main() { gl_Position = vec4(p, 0.0, 1.0); }';

  function glow(host) {
    const canvas = document.createElement('canvas');
    canvas.className = 'block size-full';
    let gl = null;
    try { gl = canvas.getContext('webgl', { alpha: false, antialias: false }); } catch { return; }
    if (!gl) return;
    const made = gl.createProgram();
    for (const [type, source] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, FRAGMENT]]) {
      const shader = gl.createShader(type);
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      gl.attachShader(made, shader);
    }
    gl.bindAttribLocation(made, 0, 'p');
    gl.linkProgram(made);
    if (!gl.getProgramParameter(made, gl.LINK_STATUS)) return;
    host.append(canvas);
    gl.useProgram(made);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    const resolution = gl.getUniformLocation(made, 'resolution');
    const time = gl.getUniformLocation(made, 'time');
    const color = gl.getUniformLocation(made, 'C2');
    const hex = host.dataset.ribbon;
    const tint = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);

    let seconds = 0, last = 0, frame = 0, inView = true;
    const draw = () => {
      const scale = Math.min(devicePixelRatio || 1, 900 / Math.max(canvas.clientWidth, 1));
      const width = Math.max(1, Math.round(canvas.clientWidth * scale));
      const height = Math.max(1, Math.round(canvas.clientHeight * scale));
      if (canvas.width !== width || canvas.height !== height) { canvas.width = width; canvas.height = height; }
      gl.viewport(0, 0, width, height);
      gl.uniform2f(resolution, width, height);
      gl.uniform1f(time, seconds);
      gl.uniform3f(color, ...tint);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    };
    const still = () => document.documentElement.hasAttribute('data-reduce-motion')
      || matchMedia('(prefers-reduced-motion: reduce)').matches;
    const tick = (now) => {
      frame = 0;
      // Removed from the page: release the canvas.
      if (!host.isConnected) { sight.disconnect(); gl.getExtension('WEBGL_lose_context')?.loseContext(); return; }
      seconds += Math.min((now - last) / 1000, 0.1);
      last = now;
      draw();
      play();
    };
    const play = () => {
      if (frame || !inView || still()) return;
      last = performance.now();
      frame = requestAnimationFrame(tick);
    };
    const sight = new IntersectionObserver(([entry]) => {
      inView = entry?.isIntersecting ?? true;
      cancelAnimationFrame(frame);
      frame = 0;
      draw();
      play();
    });
    sight.observe(canvas);
  }

  const look = () => {
    for (const host of document.querySelectorAll('[data-ribbon]:not([data-lit])')) {
      host.dataset.lit = 'true';
      glow(host);
    }
  };
  addEventListener('DOMContentLoaded', () => {
    new MutationObserver(look).observe(document.body, { childList: true, subtree: true });
    look();
  });
})();
"#;
