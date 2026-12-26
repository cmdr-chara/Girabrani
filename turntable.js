// Model units are record radii. The platter is in the XY plane, facing +Z.
// The DOM buttons stay on that same plane for pointer and keyboard input.
(() => {
  if (!window.THREE || saveData) return;
  const surface = select('.model');
  const plinth = select('.plinth');
  const assembly = select('.assembly');
  const returnDisc = select('.return-disc');
  const footerPlane = select('.return-disc i');
  const rewind = select('.rewind');
  const radians = Math.PI / 180;
  const pivot = new THREE.Vector2(1.05, .4);
  const armHeight = .105;
  const armAngle = { value: 20 * radians };
  const armShadow = { value: 1 };
  const lift = { value: 1 };
  const spin = { value: 0 };
  const scene = new THREE.Scene();
  const camera = new THREE.PerspectiveCamera(30, 1, 1, 80);
  const deck = new THREE.Group();
  deck.matrixAutoUpdate = false;
  scene.add(deck);

  const vertex = `
    varying vec3 vPosition;
    varying vec3 vNormal;
    varying vec2 vDisc;
    void main() {
      vec4 view = modelViewMatrix * vec4(position, 1.);
      vPosition = view.xyz;
      vNormal = normalMatrix * normal;
      vDisc = position.xy;
      gl_Position = projectionMatrix * view;
    }
  `;

  // Reflections of two strip lights, a softbox and the red horizon.
  const metal = `
    varying vec3 vPosition;
    varying vec3 vNormal;
    uniform vec3 tint;
    uniform float polish;
    uniform float opacity;
    float panel(float distance, float width) {
      float aa = min(.12, fwidth(distance) * .6);
      return 1. - smoothstep(max(0., width * .2 - aa), width + aa, abs(distance));
    }
    void main() {
      vec3 n = normalize(vNormal);
      vec3 view = normalize(-vPosition);
      vec3 r = reflect(-view, n);
      float fresnel = pow(1. - clamp(dot(n, view), 0., 1.), 3.);
      float diffuse = .19 + .5 * max(0., dot(n, normalize(vec3(-.5,.8,.45))));
      vec3 studio = vec3(.07,.08,.1) * (1. + r.y);
      studio += vec3(1.,.96,.89) * (1.1 * panel(r.x + .46 + .19 * r.y, .24)
                               + .62 * panel(r.x - .65, .125));
      studio += vec3(.61,.73,1.) * panel(r.y - .72, .23);
      studio += vec3(1.,.14,.035) * (panel(r.y + .52, .38) + panel(r.x - .93, .12));
      vec3 color = tint * diffuse + studio * (polish + .11 * fresnel);
      gl_FragColor = vec4(color, opacity);
      #include <colorspace_fragment>
    }
  `;

  const vinyl = `
    varying vec3 vPosition;
    varying vec3 vNormal;
    varying vec2 vDisc;
    uniform vec2 pivot;
    uniform float angle;
    uniform float shadeStrength;
    uniform float spin;

    float stripe(float x, float width) {
      return exp(-x*x / (width*width));
    }
    float track(float r, float frequency, float phase) {
      float detail = 1. - smoothstep(1.5, 4., fwidth(r) * frequency);
      return detail * sin(frequency*r + phase);
    }
    float shadow(vec2 p) {
      // Transform the receiving surface into the arm's rotating frame.
      float c = cos(angle), s = sin(angle);
      vec2 q = mat2(c,s,-s,c) * (p - pivot + vec2(-.047,.06));
      float stem = length(q - vec2(0.,clamp(q.y,-.9,0.)));
      float head = length(q - vec2(-.035,clamp(q.y,-1.015,-.855)));
      float base = length(q);
      float shade = .64 * stripe(stem,.07) + .92 * stripe(head,.12) + .9 * stripe(base,.18);
      return 1. - shadeStrength * min(.94, shade);
    }
    void main() {
      float r = length(vDisc);
      float a = atan(vDisc.y, vDisc.x);
      vec3 view = normalize(-vPosition);
      vec3 normal = normalize(vNormal);
      vec3 reflection = reflect(-view, normal);
      // Highlights follow the groove tangent, while the fine pressing
      // irregularities stay attached to the spinning surface.
      float light = .89 + reflection.x * .76 + vPosition.x * .12;
      float ray = sin(a - light);
      float flare = stripe(ray,.32) * .18 + stripe(ray + .06,.11) * .17;
      float soft = stripe(sin(a + .53),.43) * .082;
      float rings = .86 + .14 * track(r, 414., .2 * sin(5.*(a + spin)))
                         + .09 * track(r, 952., 1.)
                         + .04 * track(r, 192., .5);
      float gaps = stripe(r - .458,.006) + stripe(r - .61,.007)
                 + stripe(r - .779,.005) + stripe(r - .915,.006);
      float band = 1. - .78 * min(1., gaps);
      float edge = smoothstep(.959,.965,r);
      float specular = (flare + soft) * rings * band * (1. - .66 * edge);
      vec3 color = vec3(.0065,.0067,.008) + vec3(.94,.95,1.) * specular;
      color += vec3(.4,.048,.008) * pow(r,8.) * stripe(sin(a+.21),.45);
      color += vec3(.1,.085,.068) * stripe(r-.988,.006);
      color *= mix(.4,1.,smoothstep(.38,.43,r));
      gl_FragColor = vec4(color * shadow(vDisc), 1.);
      #include <colorspace_fragment>
    }
  `;

  function finish(color, polish, opacity = { value: 1 }) {
    return new THREE.ShaderMaterial({
      vertexShader: vertex, fragmentShader: metal,
      uniforms: { tint: { value: new THREE.Color(color) }, polish: { value: polish }, opacity },
      transparent: opacity === lift
    });
  }

  function mesh(parent, geometry, material, x, y, z) {
    const part = new THREE.Mesh(geometry, material);
    part.position.set(x, y, z);
    parent.add(part);
    return part;
  }

  function cylinder(parent, material, radius, height, x, y, z, axis = 'z') {
    const part = mesh(parent, new THREE.CylinderGeometry(radius, radius, height, 64), material, x, y, z);
    if (axis === 'z') part.rotation.x = Math.PI / 2;
    if (axis === 'x') part.rotation.z = Math.PI / 2;
    return part;
  }

  function ring(parent, material, radius, thickness, z) {
    return mesh(parent, new THREE.TorusGeometry(radius, thickness, 10, radius > .5 ? 240 : 64),
      material, 0, 0, z);
  }

  // Share the CSS artwork. Its embedded WebP works with WebGL over file://.
  async function labelMap(property) {
    const image = new Image();
    const url = getComputedStyle(label).getPropertyValue(property);
    image.src = url.match(/data:image\/webp;base64,[\w+/=]+/)[0];
    await image.decode();
    const texture = new THREE.CanvasTexture(image);
    texture.colorSpace = THREE.SRGBColorSpace;
    texture.anisotropy = 8;
    return texture;
  }

  function buildRecord(texture) {
    const edge = finish('#121015', .12);
    const silver = finish('#817872', .8);
    const profile = [[.98,-.051],[.996,-.048],[1,-.04],[1,-.012],[.995,-.004],[.989,0]];
    const side = new THREE.LatheGeometry(profile.map(([r,z]) => new THREE.Vector2(r,z)), 256);
    mesh(deck, side, edge, 0, 0, 0).rotation.x = Math.PI / 2;
    ring(deck, finish('#f24011', .18), .996, .003, -.039);
    ring(deck, edge, .993, .005, -.005);
    const face = new THREE.ShaderMaterial({
      vertexShader: vertex, fragmentShader: vinyl,
      uniforms: { angle: armAngle, shadeStrength: armShadow, spin, pivot: { value: pivot } }
    });
    mesh(deck, new THREE.CircleGeometry(.993, 256), face, 0, 0, 0);
    const paper = new THREE.MeshBasicMaterial({ map: texture });
    const sticker = mesh(deck, new THREE.CircleGeometry(1, 192), paper, 0, 0, .001);
    const seam = ring(deck, edge, .382, .004, .001);
    cylinder(deck, edge, .025, .009, 0, 0, .006);
    cylinder(deck, silver, .015, .024, 0, 0, .018);
    ring(deck, silver, .012, .003, .029);
    return { sticker, seam };
  }

  function buildArm() {
    const chrome = finish('#777571', .8, lift);
    const black = finish('#17161b', .095, lift);
    const rubber = finish('#0c0c10', .025, lift);
    const alloy = finish('#424047', .4, lift);
    const red = finish('#ff3d10', .11, lift);
    const hub = new THREE.Group();
    hub.position.set(pivot.x, pivot.y, 0);
    deck.add(hub);
    cylinder(hub, rubber, .138, .082, 0, 0, -.035);
    cylinder(hub, alloy, .133, .052, 0, 0, .025);
    ring(hub, chrome, .127, .006, .049);
    ring(hub, red, .132, .003, .007);
    cylinder(hub, black, .111, .047, 0, 0, .068);
    ring(hub, chrome, .101, .004, .092);
    const boom = new THREE.Group();
    hub.add(boom);
    boom.position.z = armHeight;
    cylinder(boom, alloy, .056, .197, 0, 0, 0, 'x');
    for (const x of [-.092,.092]) {
      cylinder(boom, chrome, .045, .021, x, 0, 0, 'x');
      cylinder(boom, black, .024, .026, x, 0, 0, 'x');
    }
    cylinder(boom, chrome, .022, .22, 0, .12, 0, 'y');
    // One continuous bevelled profile avoids coincident end caps on the weight.
    const profile = [
      [0,.092],[.067,.092],[.074,.093],[.079,.098],[.081,.105],
      [.081,.196],[.078,.205],[.071,.21],[.063,.211],[0,.211]
    ];
    const weight = new THREE.LatheGeometry(profile.map(([r,y]) => new THREE.Vector2(r,y)), 80);
    mesh(boom, weight, black, 0, 0, 0);
    for (const y of [.109,.191]) {
      const trim = new THREE.TorusGeometry(.0805, .003, 12, 80);
      mesh(boom, trim, alloy, 0, y, 0).rotation.x = Math.PI / 2;
    }
    cylinder(boom, alloy, .041, .142, 0, -.033, 0, 'y');
    cylinder(boom, chrome, .042, .009, 0, -.103, 0, 'y');
    const path = new THREE.CatmullRomCurve3([
      new THREE.Vector3(0, -.09, 0), new THREE.Vector3(0, -.49, 0),
      new THREE.Vector3(.017, -.67, 0), new THREE.Vector3(.01, -.746, -.003),
      new THREE.Vector3(-.016, -.846, -.009)
    ]);
    mesh(boom, new THREE.TubeGeometry(path, 32, .022, 20, false), chrome, 0, 0, 0);
    const shell = new THREE.Group();
    shell.rotation.z = -15 * radians;
    shell.position.set(-.016, -.846, -.009);
    boom.add(shell);
    cylinder(shell, black, .036, .091, 0, .047, 0, 'y');
    cylinder(shell, chrome, .037, .015, 0, .076, 0, 'y');
    cylinder(shell, alloy, .0365, .01, 0, .045, 0, 'y');
    const outline = new THREE.Shape();
    outline.moveTo(-.061, 0);
    outline.lineTo(.061, 0);
    outline.lineTo(.077, -.16);
    outline.lineTo(.056, -.193);
    outline.lineTo(-.056, -.193);
    outline.lineTo(-.077, -.16);
    outline.closePath();
    const housing = new THREE.ExtrudeGeometry(outline, {
      depth: .034, bevelSize: .006, bevelThickness: .008, bevelSegments: 3
    });
    mesh(shell, housing, black, 0, 0, -.017);
    mesh(shell, new THREE.BoxGeometry(.114,.14,.04), rubber, 0,-.121,-.043);
    mesh(shell, new THREE.BoxGeometry(.127,.085,.036), red, 0,-.157,-.047);
    cylinder(shell, chrome, .005, .036, 0, -.174, -.078);
    cylinder(shell, alloy, .011, .144, .132, -.097, .007, 'x');
    cylinder(shell, black, .016, .063, .181, -.097, .007, 'x');
    for (const x of [-.037,.037]) {
      cylinder(shell, chrome, .014, .009, x, -.049, .028);
      mesh(shell, new THREE.BoxGeometry(.021,.004,.003), rubber, x,-.049,.033).rotation.z = .65;
    }
    for (const y of [-.105,-.125,-.145]) {
      mesh(shell, new THREE.BoxGeometry(.068,.007,.003), rubber, 0,y,.026);
    }
    return { hub, boom };
  }

  async function setup() {
    const gl = surface.getContext('webgl2', { alpha: true, antialias: true, powerPreference: 'low-power' });
    if (!gl) return;
    const renderer = new THREE.WebGLRenderer({ canvas: surface, context: gl, alpha: true });
    const [paper, artwork] = await Promise.all([labelMap('background-image'), labelMap('--album')]);
    const { sticker, seam } = buildRecord(paper);
    const album = mesh(deck, sticker.geometry, new THREE.MeshBasicMaterial({
      map: artwork, transparent: true
    }), 0, 0, .002);
    const { hub, boom } = buildArm();
    let queued = false;
    let transitioning = false;
    let poseDirty = true;
    let progress = 0;
    let labelRadius = .38;
    let landing = 0;
    let hidden = false;
    let footer = false;
    let footerAngle = 0;
    let playAngle = 0;

    function resize() {
      const host = footer ? returnDisc : stage;
      const size = host.offsetWidth;
      const depth = parseFloat(getComputedStyle(host).perspective) * 2 / size;
      const pixels = Math.min(1920, Math.ceil(size * 1.4 * 2));
      renderer.setSize(pixels, pixels, false);
      camera.position.z = depth;
      camera.fov = 2 * Math.atan(1.4 / depth) / radians;
      camera.updateProjectionMatrix();
      if (!footer) stage.style.setProperty('--arm-height', size * armHeight / 2 + 'px');
      poseDirty = true;
      schedule();
    }

    function schedule() {
      if (!queued && (footer || !hidden) && !gl.isContextLost()) {
        queued = true;
        requestAnimationFrame(draw);
      }
    }

    function draw() {
      queued = false;
      if ((!footer && hidden) || gl.isContextLost()) return;
      if (poseDirty || transitioning) {
        // Match the perspective and interpolated CSS rotation of the hit
        // targets, converting from the browser's downward Y axis.
        const plane = footer ? footerPlane : plinth;
        const matrix = new DOMMatrixReadOnly(getComputedStyle(plane).transform);
        deck.matrix.set(
          matrix.m11, -matrix.m21, matrix.m31, 0,
          -matrix.m12, matrix.m22, -matrix.m32, 0,
          matrix.m13, -matrix.m23, matrix.m33, 0,
          0, 0, 0, 1
        );
        deck.matrixWorldNeedsUpdate = true;
        poseDirty = false;
      }
      spin.value = footer ? footerAngle : playAngle;
      sticker.rotation.z = -spin.value;
      sticker.scale.setScalar(footer ? .38 : labelRadius);
      seam.scale.setScalar(sticker.scale.x / .38);
      boom.rotation.z = -armAngle.value;
      album.visible = !footer && landing > 0;
      album.scale.copy(sticker.scale);
      album.material.opacity = landing;
      const drop = armEntrance?.effect.getComputedTiming().progress ?? 1;
      const raised = reduce.matches ? 0 : 1 - drop + (1 - lift.value) * .65;
      const held = drag?.needle && !reduce.matches;
      boom.rotation.x = -.24 * raised - (held ? .07 : 0);
      boom.rotation.z += .28 * raised;
      armShadow.value = footer ? 0 : lift.value * (1 - Math.min(1, raised)) * (held ? .6 : 1);
      hub.visible = !footer && lift.value > 0;
      renderer.render(scene, camera);
      (footer ? returnDisc : stage).classList.add('modeled');
      if (transitioning || drop < 1) schedule();
    }

    function transition(event) {
      if (event.target !== (footer ? footerPlane : plinth) || event.propertyName !== 'transform') return;
      transitioning = event.type === 'transitionrun';
      poseDirty = true;
      schedule();
    }
    for (const type of ['transitionrun','transitionend','transitioncancel']) {
      plinth.addEventListener(type, transition);
      footerPlane.addEventListener(type, transition);
    }
    function showFallback() {
      stage.classList.remove('modeled');
      returnDisc.classList.remove('modeled');
    }

    function rotateFooter() {
      if (!footer) return;
      const remaining = Math.max(0, document.documentElement.scrollHeight - innerHeight - scrollY);
      footerAngle = -12 * radians + (reduce.matches ? 0 : remaining / innerHeight * Math.PI);
      schedule();
    }

    // Both ends of the page use the same vinyl, texture and WebGL context.
    // Move the canvas before the lower scene enters the viewport.
    new IntersectionObserver(([entry]) => {
      if (footer === entry.isIntersecting) return;
      footer = entry.isIntersecting;
      transitioning = false;
      showFallback();
      const host = footer ? returnDisc : assembly;
      host.append(surface);
      rotateFooter();
      resize();
    }, { rootMargin: '180px' }).observe(rewind);
    window.addEventListener('scroll', rotateFooter, { passive: true });
    reduce.addEventListener('change', rotateFooter);
    surface.addEventListener('webglcontextlost', showFallback);
    surface.addEventListener('webglcontextrestored', resize);
    needle.addEventListener('pointerdown', schedule);
    needle.addEventListener('lostpointercapture', schedule);
    const layout = new ResizeObserver(resize);
    layout.observe(stage);
    layout.observe(returnDisc);
    turntable = {
      playhead(angle, timeFraction) {
        playAngle = angle * radians;
        armAngle.value = (20 + timeFraction * 25) * radians;
        if (visible && !footer) schedule();
      },
      pose(t, radius, reveal, blend) {
        const wasHidden = hidden;
        hidden = t === 1 && reveal === 1;
        if (t === progress && !poseDirty && wasHidden === hidden) return;
        progress = t;
        labelRadius = radius;
        landing = blend;
        lift.value = Math.max(0, 1 - t * 3);
        poseDirty = true;
        schedule();
      }
    };
    resize();
    render();
    scrollPose();
  }

  document.fonts.ready.then(setup).catch(() => stage.classList.remove('modeled'));
})();
