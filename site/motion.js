(() => {
  const SANS = '-apple-system, BlinkMacSystemFont, "SF Pro Display", "SF Pro Text", "Helvetica Neue", Arial, sans-serif';
  const MONO = '"SF Mono", ui-monospace, SFMono-Regular, Menlo, Consolas, monospace';

  function clamp(v, lo = 0, hi = 1) {
    return Math.max(lo, Math.min(hi, v));
  }

  function lerp(a, b, t) {
    return a + (b - a) * clamp(t);
  }

  function seg(p, start, end) {
    if (end <= start) return p >= end ? 1 : 0;
    return clamp((p - start) / (end - start));
  }

  function easeOutExpo(t) {
    t = clamp(t);
    return t >= 1 ? 1 : 1 - Math.pow(2, -10 * t);
  }

  function easeInOutCubic(t) {
    t = clamp(t);
    return t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2;
  }

  function easeOutBack(t) {
    t = clamp(t);
    const c1 = 1.70158;
    const c3 = c1 + 1;
    return 1 + c3 * Math.pow(t - 1, 3) + c1 * Math.pow(t - 1, 2);
  }

  function rgba(c, a) {
    return `rgba(${c[0]}, ${c[1]}, ${c[2]}, ${clamp(a)})`;
  }

  function roundRect(ctx, x, y, w, h, r) {
    const rad = Math.min(r, Math.abs(w) / 2, Math.abs(h) / 2);
    ctx.beginPath();
    if (typeof ctx.roundRect === 'function') {
      ctx.roundRect(x, y, w, h, rad);
      return;
    }
    ctx.moveTo(x + rad, y);
    ctx.arcTo(x + w, y, x + w, y + h, rad);
    ctx.arcTo(x + w, y + h, x, y + h, rad);
    ctx.arcTo(x, y + h, x, y, rad);
    ctx.arcTo(x, y, x + w, y, rad);
    ctx.closePath();
  }

  function drawClippedKineticText(ctx, text, x, y, fontStr, color, progress, align = 'center') {
    const t = easeOutExpo(progress);
    if (t <= 0.01) return;
    ctx.save();
    ctx.font = fontStr;
    ctx.textAlign = align;
    ctx.textBaseline = 'alphabetic';
    const metrics = ctx.measureText(text);
    const asc = (metrics && metrics.actualBoundingBoxAscent) || 64;
    const desc = (metrics && metrics.actualBoundingBoxDescent) || 16;
    const width = (metrics && metrics.width) || text.length * 24;
    const clipX = align === 'center' ? x - width / 2 - 40 : x - 20;
    const clipW = width + 80;
    ctx.beginPath();
    ctx.rect(clipX, y - asc - 10, clipW, asc + desc + 20);
    ctx.clip();

    ctx.globalAlpha *= clamp(t * 1.4);
    ctx.fillStyle = color;
    const dy = (1 - t) * (asc + 14);
    ctx.fillText(text, x, y + dy);
    ctx.restore();
  }

  function initCanvasStage(canvas, onResize) {
    const state = {
      canvas,
      ctx: canvas.getContext('2d', { alpha: false }),
      cssW: 1280,
      cssH: 720,
      dpr: 2,
      backingW: 2560,
      backingH: 1440,
    };

    function syncSize() {
      const rect = canvas.getBoundingClientRect ? canvas.getBoundingClientRect() : null;
      const w = Math.max(320, Math.round((rect && rect.width) || 1280));
      const h = Math.max(240, Math.round((rect && rect.height) || 720));
      const dpr = Math.max(2, Math.min(3, (typeof window !== 'undefined' && window.devicePixelRatio) || 2));
      const bw = Math.round(w * dpr);
      const bh = Math.round(h * dpr);
      if (canvas.width !== bw || canvas.height !== bh) {
        canvas.width = bw;
        canvas.height = bh;
      }
      state.cssW = w;
      state.cssH = h;
      state.dpr = dpr;
      state.backingW = bw;
      state.backingH = bh;
      if (onResize) onResize(state);
    }

    if (typeof ResizeObserver !== 'undefined') {
      const ro = new ResizeObserver(syncSize);
      ro.observe(canvas);
    }
    if (typeof window !== 'undefined' && window.addEventListener) {
      window.addEventListener('resize', syncSize, { passive: true });
    }
    syncSize();
    return state;
  }

  // Deterministic micro-starfield / particle layout
  const STARS = Array.from({ length: 64 }, (_, i) => ({
    x: ((i * 73 + 19) % 997) / 997,
    y: ((i * 151 + 43) % 991) / 991,
    r: 0.8 + ((i * 29) % 10) * 0.14,
    phase: i * 0.7,
  }));

  function drawHeroScene(ctx, w, h, p, timeSec, ptr) {
    ctx.fillStyle = '#fafafc';
    ctx.fillRect(0, 0, w, h);

    const scale = Math.min(w / 1280, h / 640);
    const cx = w * 0.5 + ptr.x * 24;
    const cy = h * 0.44 + ptr.y * 14;

    // Atmospheric cobalt top-left glow
    const blueX = cx - w * 0.14;
    const blueY = cy - h * 0.10;
    const blueGlow = ctx.createRadialGradient(blueX, blueY, 16, blueX, blueY, 540 * scale);
    blueGlow.addColorStop(0, 'rgba(0, 113, 227, 0.08)');
    blueGlow.addColorStop(0.55, 'rgba(0, 102, 204, 0.03)');
    blueGlow.addColorStop(1, 'rgba(250, 250, 252, 0)');
    ctx.fillStyle = blueGlow;
    ctx.fillRect(0, 0, w, h);

    // Opposite subtle warm glow
    const warmX = cx + w * 0.18;
    const warmY = cy + h * 0.14;
    const warmGlow = ctx.createRadialGradient(warmX, warmY, 12, warmX, warmY, 440 * scale);
    warmGlow.addColorStop(0, 'rgba(245, 99, 0, 0.05)');
    warmGlow.addColorStop(0.6, 'rgba(245, 99, 0, 0.015)');
    warmGlow.addColorStop(1, 'rgba(250, 250, 252, 0)');
    ctx.fillStyle = warmGlow;
    ctx.fillRect(0, 0, w, h);

    // Delicate concentric precision orbital arcs
    const baseExpand = 1 + p * 0.18 + 0.015 * Math.sin(timeSec * 0.8);
    const rings = [220, 340, 465];
    rings.forEach((baseR, idx) => {
      const r = baseR * scale * baseExpand;
      const startAngle = timeSec * (idx % 2 === 0 ? 0.08 : -0.06) + idx * 1.1;
      ctx.beginPath();
      ctx.arc(cx, cy, r, startAngle, startAngle + Math.PI * 1.65);
      ctx.strokeStyle = `rgba(0, 102, 204, ${0.09 - idx * 0.018})`;
      ctx.lineWidth = 1;
      ctx.stroke();

      // Precision orbital tick
      const tickAngle = startAngle + Math.PI * 0.4;
      const tx = cx + Math.cos(tickAngle) * r;
      const ty = cy + Math.sin(tickAngle) * r;
      ctx.fillStyle = 'rgba(0, 102, 204, 0.16)';
      ctx.beginPath();
      ctx.arc(tx, ty, 2.2 * scale, 0, Math.PI * 2);
      ctx.fill();
    });

    // Subtle geometric drifting ambient micro-dots
    STARS.slice(0, 24).forEach((s, idx) => {
      const driftX = ((s.x * w + timeSec * (idx % 2 === 0 ? 6 : -4)) % w + w) % w;
      const driftY = ((s.y * h + p * 36 + Math.sin(timeSec * 0.7 + s.phase) * 8) % h + h) % h;
      ctx.fillStyle = idx % 5 === 0 ? 'rgba(245, 99, 0, 0.14)' : 'rgba(0, 102, 204, 0.14)';
      ctx.beginPath();
      ctx.arc(driftX, driftY, s.r * 1.1 * scale, 0, Math.PI * 2);
      ctx.fill();
    });
  }

  function drawSiliconScene(ctx, w, h, p, timeSec, ptr) {
    // Base studio canvas
    ctx.fillStyle = '#000000';
    ctx.fillRect(0, 0, w, h);

    const scale = Math.min(w / 1280, h / 720);
    // Focal visual rests in upper-middle so lower-third HTML copy sits in clean breathing room
    const cx = w * 0.5 + ptr.x * 20;
    const cy = h * 0.42 + ptr.y * 12;

    // Breathing cobalt-to-indigo radial light field (visible immediately from p = 0)
    const glowPulse = 0.26 + 0.10 * Math.sin(p * Math.PI) + 0.03 * Math.sin(timeSec * 1.4);
    const grad = ctx.createRadialGradient(cx, cy, 18, cx, cy, 520 * scale);
    grad.addColorStop(0, `rgba(41, 151, 255, ${glowPulse})`);
    grad.addColorStop(0.45, 'rgba(30, 58, 128, 0.16)');
    grad.addColorStop(1, 'rgba(0, 0, 0, 0)');
    ctx.fillStyle = grad;
    ctx.fillRect(0, 0, w, h);

    // Subtle concentric studio light rings
    [195, 290, 395].forEach((radius, idx) => {
      ctx.beginPath();
      ctx.arc(cx, cy, radius * scale * (1 + 0.02 * Math.sin(timeSec * 0.9 + idx)), 0, Math.PI * 2);
      ctx.strokeStyle = `rgba(41, 151, 255, ${0.11 - idx * 0.025})`;
      ctx.lineWidth = 1;
      ctx.stroke();
    });

    // Atmospheric particle field visible throughout, brightening in Beat 5 finale
    const finBoost = easeOutExpo(seg(p, 0.86, 0.98));
    STARS.forEach((s) => {
      const tw = (0.14 + 0.35 * finBoost) * (0.45 + 0.55 * Math.sin(timeSec * 1.6 + s.phase));
      ctx.fillStyle = `rgba(205, 224, 255, ${tw})`;
      ctx.beginPath();
      ctx.arc(s.x * w + ptr.x * 6, s.y * h + ptr.y * 4, s.r * scale, 0, Math.PI * 2);
      ctx.fill();
    });

    // Oversized low-contrast kinetic background watermark ("R1" / "RUST") drifting opposite horizontally
    const wmAlpha = 1 - easeInOutCubic(seg(p, 0.68, 0.80));
    if (wmAlpha > 0.01) {
      ctx.save();
      ctx.globalAlpha = wmAlpha;
      const wmSize = Math.round(250 * scale);
      ctx.font = `700 ${wmSize}px ${SANS}`;
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      const drift = lerp(-90, 90, p) * scale;

      ctx.fillStyle = 'rgba(255, 255, 255, 0.055)';
      ctx.fillText('R1', cx - 220 * scale - drift, cy - 34 * scale);

      ctx.strokeStyle = 'rgba(41, 151, 255, 0.12)';
      ctx.lineWidth = 1.5 * scale;
      ctx.strokeText('RUST', cx + 190 * scale + drift, cy + 44 * scale);
      ctx.restore();
    }

    // BEAT 1 (0.00 -> 0.24): Luminous studio horizon line waking up
    const horizonFade = 1 - easeInOutCubic(seg(p, 0.22, 0.34));
    if (horizonFade > 0.01) {
      ctx.save();
      ctx.globalAlpha = horizonFade;
      const horizonW = lerp(0.42, 0.84, easeOutExpo(seg(p, 0.0, 0.18))) * w;
      const hGrad = ctx.createLinearGradient(cx - horizonW / 2, 0, cx + horizonW / 2, 0);
      hGrad.addColorStop(0, 'rgba(41, 151, 255, 0)');
      hGrad.addColorStop(0.5, 'rgba(41, 151, 255, 0.85)');
      hGrad.addColorStop(1, 'rgba(41, 151, 255, 0)');
      ctx.fillStyle = hGrad;
      ctx.fillRect(cx - horizonW / 2, cy, horizonW, 1.5 * scale);
      ctx.restore();
    }

    // BEATS 1–3 (0.00 -> 0.72): Machined R1 Die (always visibly present from p = 0) + 45° PCB Traces
    const dieFade = 1 - easeInOutCubic(seg(p, 0.65, 0.74));
    if (dieFade > 0.01) {
      ctx.save();
      ctx.globalAlpha = dieFade;

      const spread = easeInOutCubic(seg(p, 0.42, 0.58));
      const lockIn = easeOutExpo(seg(p, 0.00, 0.36));
      const dieZoom = lerp(0.78, 1.04, lockIn) * (1 - spread * 0.16);
      const dw = 236 * scale * dieZoom;
      const dh = 236 * scale * dieZoom;
      const dx = cx - dw / 2;
      const dy = cy - dh / 2;

      // Orthogonal 45-degree PCB traces & subsystem nodes (Beat 3)
      if (spread > 0.02) {
        const cards = [
          { ox: -385, oy: -135, title: 'TOKIO ASYNC', sub: 'Single-flight token refresh', accent: [41, 151, 255] },
          { ox: 150, oy: -135, title: 'RATATUI 60FPS', sub: 'Mouse tracking + Vim map', accent: [74, 222, 128] },
          { ox: -385, oy: 55, title: 'ARGON2ID + KEYRING', sub: '0600 sealed credentials', accent: [245, 99, 0] },
          { ox: 150, oy: 55, title: 'SEROVAL + POSTGREST', sub: '57014 timeout ladder', accent: [41, 151, 255] },
        ];
        cards.forEach((c, idx) => {
          const cardProg = easeOutExpo(seg(p, 0.42 + idx * 0.03, 0.58 + idx * 0.03));
          const tx = cx + c.ox * scale * cardProg;
          const ty = cy + c.oy * scale * cardProg;
          const cw = 235 * scale;
          const ch = 78 * scale;
          const targetX = c.ox < 0 ? tx + cw : tx;
          const targetY = ty + ch / 2;
          const elbowX = cx + (c.ox < 0 ? -152 : 152) * scale;
          const elbowY = targetY;

          ctx.beginPath();
          ctx.moveTo(cx, cy);
          ctx.lineTo(elbowX, elbowY);
          ctx.lineTo(targetX, targetY);
          ctx.strokeStyle = rgba(c.accent, 0.72 * cardProg);
          ctx.lineWidth = 2 * scale;
          ctx.stroke();

          const pt = (p * 5 + idx * 0.25 + timeSec * 0.45) % 1;
          const px = pt < 0.5 ? lerp(cx, elbowX, pt * 2) : lerp(elbowX, targetX, (pt - 0.5) * 2);
          const py = pt < 0.5 ? lerp(cy, elbowY, pt * 2) : lerp(elbowY, targetY, (pt - 0.5) * 2);
          ctx.fillStyle = '#ffffff';
          ctx.beginPath();
          ctx.arc(px, py, 3.2 * scale, 0, Math.PI * 2);
          ctx.fill();

          roundRect(ctx, tx, ty, cw, ch, 14 * scale);
          ctx.fillStyle = `rgba(22, 22, 23, ${0.92 * cardProg})`;
          ctx.fill();
          ctx.strokeStyle = rgba(c.accent, 0.55 * cardProg);
          ctx.lineWidth = 1.5 * scale;
          ctx.stroke();

          ctx.font = `700 ${Math.round(13 * scale)}px ${MONO}`;
          ctx.fillStyle = rgba(c.accent, cardProg);
          ctx.textAlign = 'left';
          ctx.fillText(c.title, tx + 15 * scale, ty + 30 * scale);

          ctx.font = `400 ${Math.round(12.5 * scale)}px ${SANS}`;
          ctx.fillStyle = `rgba(210, 210, 215, ${cardProg})`;
          ctx.fillText(c.sub, tx + 15 * scale, ty + 54 * scale);
        });
      }

      // Substrate package
      const pad = 24 * scale * dieZoom;
      roundRect(ctx, dx - pad, dy - pad, dw + pad * 2, dh + pad * 2, 24 * scale);
      ctx.fillStyle = '#161617';
      ctx.fill();
      ctx.strokeStyle = lerp(0.45, 0.85, lockIn) > 0.6 ? '#52525b' : '#3a3a40';
      ctx.lineWidth = 2 * scale;
      ctx.stroke();

      // Sequential metallic pins (already subtly emerging at p = 0, full extension by p = 0.38)
      const pinProgress = clamp(0.28 + seg(p, 0.0, 0.38) * 0.72);
      for (let i = 0; i < 9; i++) {
        const pShow = clamp(pinProgress * 9 - i * 0.7);
        if (pShow <= 0) continue;
        const off = (i - 4) * 22 * scale * dieZoom;
        const pinLen = 8 * scale * pShow;
        ctx.fillStyle = '#6e6e73';
        ctx.fillRect(cx + off - 3 * scale, dy - pad - pinLen, 6 * scale, pinLen);
        ctx.fillRect(cx + off - 3 * scale, dy + dh + pad, 6 * scale, pinLen);
        ctx.fillRect(dx - pad - pinLen, cy + off - 3 * scale, pinLen, 6 * scale);
        ctx.fillRect(dx + dw + pad, cy + off - 3 * scale, pinLen, 6 * scale);
      }

      // Die surface & cobalt rim lighting
      roundRect(ctx, dx, dy, dw, dh, 18 * scale);
      const dieGrad = ctx.createLinearGradient(dx, dy, dx + dw, dy + dh);
      dieGrad.addColorStop(0, '#181c28');
      dieGrad.addColorStop(0.5, '#0c0d13');
      dieGrad.addColorStop(1, '#141926');
      ctx.fillStyle = dieGrad;
      ctx.fill();
      ctx.strokeStyle = `rgba(41, 151, 255, ${lerp(0.55, 1.0, lockIn)})`;
      ctx.lineWidth = 2 * scale;
      ctx.stroke();

      // Idle + scroll-driven specular sheen sweep
      ctx.save();
      roundRect(ctx, dx, dy, dw, dh, 18 * scale);
      ctx.clip();
      const sweepCycle = (p * 1.4 + timeSec * 0.18) % 1;
      const sweepPos = lerp(-dw * 0.5, dw * 1.5, sweepCycle);
      const sheen = ctx.createLinearGradient(dx + sweepPos - 55 * scale, dy, dx + sweepPos + 55 * scale, dy + dh);
      sheen.addColorStop(0, 'rgba(255, 255, 255, 0)');
      sheen.addColorStop(0.5, 'rgba(255, 255, 255, 0.24)');
      sheen.addColorStop(1, 'rgba(255, 255, 255, 0)');
      ctx.fillStyle = sheen;
      ctx.fillRect(dx, dy, dw, dh);
      ctx.restore();

      // Etched die emblem & label (always legible, sharpest in Beat 2+)
      const labelLum = lerp(0.58, 1.0, easeOutExpo(seg(p, 0.06, 0.34)));
      ctx.textAlign = 'center';
      ctx.font = `700 ${Math.round(68 * scale * dieZoom)}px ${SANS}`;
      ctx.fillStyle = `rgba(245, 245, 247, ${labelLum})`;
      ctx.fillText('R1', cx, cy + 12 * scale * dieZoom);

      ctx.font = `700 ${Math.round(12.5 * scale * dieZoom)}px ${MONO}`;
      ctx.fillStyle = `rgba(41, 151, 255, ${labelLum})`;
      ctx.fillText('RUST · ZERO CHROMIUM', cx, cy + 44 * scale * dieZoom);

      ctx.font = `400 ${Math.round(10.5 * scale * dieZoom)}px ${MONO}`;
      ctx.fillStyle = `rgba(161, 161, 166, ${labelLum * 0.88})`;
      ctx.fillText('MERAKI SILICON', cx, cy + 66 * scale * dieZoom);
      ctx.restore();
    }

    // BEAT 4 (0.68 -> 0.89): Wide architectural memory benchmark bars (upper-middle band, no duplicate headline)
    const benchIn = easeOutExpo(seg(p, 0.68, 0.76));
    const benchOut = 1 - easeInOutCubic(seg(p, 0.85, 0.91));
    if (benchIn > 0.01 && benchOut > 0.01) {
      ctx.save();
      ctx.globalAlpha = benchIn * benchOut;
      const bx = w * 0.16;
      const bw = w * 0.56;
      const barProg = easeOutExpo(seg(p, 0.70, 0.84));
      const slam = easeOutBack(seg(p, 0.73, 0.83));

      ctx.textAlign = 'left';

      // Chromium bar
      const y1 = h * 0.28;
      ctx.font = `600 ${Math.round(17 * scale)}px ${SANS}`;
      ctx.fillStyle = '#d2d2d7';
      ctx.fillText('Chromium + Web Portal (idle resident memory)', bx, y1 - 14 * scale);

      roundRect(ctx, bx, y1, bw, 42 * scale, 10 * scale);
      ctx.fillStyle = '#1c1c1e';
      ctx.fill();

      roundRect(ctx, bx, y1, Math.max(20, bw * barProg), 42 * scale, 10 * scale);
      ctx.fillStyle = '#636366';
      ctx.fill();

      ctx.font = `700 ${Math.round(20 * scale)}px ${MONO}`;
      ctx.fillStyle = '#a1a1a6';
      ctx.fillText(`${Math.round(1420 * barProg)} MB`, bx + bw + 20 * scale, y1 + 28 * scale);

      // Meraki CLI bar
      const y2 = h * 0.47;
      ctx.font = `600 ${Math.round(17 * scale)}px ${SANS}`;
      ctx.fillStyle = '#f5f5f7';
      ctx.fillText('meraki-cli (Rust native binary)', bx, y2 - 14 * scale);

      roundRect(ctx, bx, y2, bw, 42 * scale, 10 * scale);
      ctx.fillStyle = '#1c1c1e';
      ctx.fill();

      const cliW = Math.max(22 * scale, bw * 0.04 * slam);
      roundRect(ctx, bx, y2, cliW, 42 * scale, 10 * scale);
      ctx.fillStyle = '#2997ff';
      ctx.fill();

      ctx.font = `700 ${Math.round(20 * scale)}px ${MONO}`;
      ctx.fillStyle = '#2997ff';
      ctx.fillText(`${Math.max(1, Math.round(14 * barProg))} MB · 0 helper processes`, bx + cliW + 20 * scale, y2 + 28 * scale);
      ctx.restore();
    }

    // BEAT 5 (0.86 -> 1.00): Luminous R1 halo ring + floating monolith emblem behind finale copy
    if (finBoost > 0.01) {
      ctx.save();
      ctx.globalAlpha = finBoost;

      const haloR = lerp(120, 154, finBoost) * scale;
      const haloGrad = ctx.createRadialGradient(cx, cy, haloR * 0.35, cx, cy, haloR * 1.45);
      haloGrad.addColorStop(0, 'rgba(41, 151, 255, 0.24)');
      haloGrad.addColorStop(0.65, 'rgba(41, 151, 255, 0.08)');
      haloGrad.addColorStop(1, 'rgba(0, 0, 0, 0)');
      ctx.fillStyle = haloGrad;
      ctx.beginPath();
      ctx.arc(cx, cy, haloR * 1.45, 0, Math.PI * 2);
      ctx.fill();

      ctx.beginPath();
      ctx.arc(cx, cy, haloR, 0, Math.PI * 2);
      ctx.strokeStyle = 'rgba(41, 151, 255, 0.65)';
      ctx.lineWidth = 2 * scale;
      ctx.stroke();

      roundRect(ctx, cx - 76 * scale, cy - 76 * scale, 152 * scale, 152 * scale, 22 * scale);
      ctx.fillStyle = '#0c0f18';
      ctx.fill();
      ctx.strokeStyle = '#2997ff';
      ctx.lineWidth = 2 * scale;
      ctx.stroke();

      ctx.textAlign = 'center';
      ctx.font = `700 ${Math.round(58 * scale)}px ${SANS}`;
      ctx.fillStyle = '#f5f5f7';
      ctx.fillText('R1', cx, cy + 14 * scale);

      ctx.font = `600 ${Math.round(11 * scale)}px ${MONO}`;
      ctx.fillStyle = '#2997ff';
      ctx.fillText('ONE BINARY', cx, cy + 44 * scale);
      ctx.restore();
    }
  }

  function drawTuiScene(ctx, w, h, p, timeSec, ptr) {
    ctx.fillStyle = '#161617';
    ctx.fillRect(0, 0, w, h);

    const scale = Math.min(w / 1280, h / 720);
    const frameZoom = lerp(0.92, 1.0, easeOutExpo(seg(p, 0.0, 0.18)));

    // Position terminal in upper-middle so lower-third beat-copy rests cleanly below it
    const availH = Math.min(h * 0.62, 500 * scale);
    const th = availH * frameZoom;
    const tw = Math.min(w * 0.88, th * (1040 / 500));
    const tx = (w - tw) / 2 + ptr.x * 16;
    const ty = h * 0.08 + (availH - th) * 0.5 + ptr.y * 8;
    const uScale = th / 500;

    // Ambient studio indigo/cobalt radial aura behind terminal
    const cxGlow = tx + tw / 2;
    const cyGlow = ty + th / 2;
    const aura = ctx.createRadialGradient(cxGlow, cyGlow, 20, cxGlow, cyGlow, tw * 0.68);
    aura.addColorStop(0, 'rgba(41, 151, 255, 0.20)');
    aura.addColorStop(0.55, 'rgba(99, 102, 241, 0.08)');
    aura.addColorStop(1, 'rgba(22, 22, 23, 0)');
    ctx.fillStyle = aura;
    ctx.fillRect(0, 0, w, h);

    // Iris collapse at final :q beat
    const collapse = easeInOutCubic(seg(p, 0.88, 0.96));
    if (collapse < 0.99) {
      ctx.save();
      if (collapse > 0.01) {
        const collapsedH = Math.max(4 * uScale, th * (1 - collapse));
        const cyFrame = ty + th / 2;
        ctx.beginPath();
        ctx.rect(tx - 10, cyFrame - collapsedH / 2, tw + 20, collapsedH);
        ctx.clip();
      }

      roundRect(ctx, tx - 3, ty - 3, tw + 6, th + 6, 18 * uScale);
      ctx.fillStyle = 'rgba(41, 151, 255, 0.16)';
      ctx.fill();

      roundRect(ctx, tx, ty, tw, th, 15 * uScale);
      ctx.fillStyle = '#0e0f14';
      ctx.fill();
      ctx.strokeStyle = '#3f4252';
      ctx.lineWidth = 1.8 * uScale;
      ctx.stroke();

      // Window chrome
      ctx.strokeStyle = '#272935';
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.moveTo(tx, ty + 36 * uScale);
      ctx.lineTo(tx + tw, ty + 36 * uScale);
      ctx.stroke();

      ['#ff5f57', '#febc2e', '#28c840'].forEach((c, i) => {
        ctx.fillStyle = c;
        ctx.beginPath();
        ctx.arc(tx + (20 + i * 18) * uScale, ty + 18 * uScale, 5 * uScale, 0, Math.PI * 2);
        ctx.fill();
      });

      ctx.textAlign = 'center';
      ctx.font = `500 ${Math.round(12 * uScale)}px ${MONO}`;
      ctx.fillStyle = '#8e95a8';
      ctx.fillText('meraki — 120×34 — zsh', tx + tw / 2, ty + 22 * uScale);

      // TUI Header bar
      const bx = tx + 16 * uScale;
      const by = ty + 46 * uScale;
      roundRect(ctx, bx, by, 70 * uScale, 21 * uScale, 5 * uScale);
      ctx.fillStyle = '#818cf8';
      ctx.fill();
      ctx.textAlign = 'left';
      ctx.font = `700 ${Math.round(12.5 * uScale)}px ${MONO}`;
      ctx.fillStyle = '#11131a';
      ctx.fillText('meraki', bx + 11 * uScale, by + 14.5 * uScale);

      const spinner = ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧'][Math.floor(timeSec * 12) % 8];
      ctx.font = `500 ${Math.round(12.5 * uScale)}px ${MONO}`;
      ctx.fillStyle = '#e5e7eb';
      ctx.fillText(`Joshua W.  ·  93.4% A (3.88 GPA)  ·  ${p < 0.22 ? spinner + ' hydrating' : '✓ synced'}`, bx + 84 * uScale, by + 14.5 * uScale);

      // 3-pane layout
      const py = by + 30 * uScale;
      const ph = th - 126 * uScale;
      const sw = tw * 0.21;
      const lw = tw * 0.36;
      const dw = tw - 32 * uScale - sw - lw - 20 * uScale;

      const activeTab = p < 0.54 ? 2 : 3;
      roundRect(ctx, bx, py, sw, ph, 10 * uScale);
      ctx.strokeStyle = '#383c4c';
      ctx.lineWidth = 1.4 * uScale;
      ctx.stroke();

      const tabs = ['1 Overview', '2 Classes', '3 Assignments', '4 Grades', '5 Calendar', '7 Messages'];
      tabs.forEach((label, i) => {
        const ry = py + (22 + i * 29) * uScale;
        if (i === activeTab) {
          roundRect(ctx, bx + 8 * uScale, ry - 14 * uScale, sw - 16 * uScale, 22 * uScale, 5 * uScale);
          ctx.fillStyle = '#1c1e26';
          ctx.fill();
          ctx.fillStyle = '#f2f4f8';
          ctx.font = `700 ${Math.round(12.5 * uScale)}px ${MONO}`;
          ctx.fillText(`▎ ${label}`, bx + 14 * uScale, ry);
        } else {
          ctx.fillStyle = '#949bae';
          ctx.font = `400 ${Math.round(12.5 * uScale)}px ${MONO}`;
          ctx.fillText(`  ${label}`, bx + 14 * uScale, ry);
        }
      });

      // List pane
      const lx = bx + sw + 10 * uScale;
      roundRect(ctx, lx, py, lw, ph, 10 * uScale);
      ctx.strokeStyle = '#818cf8';
      ctx.stroke();

      const rows = [
        ['Problem Set 4: Related Rates', 'draft', '#fbbf24'],
        ['Lab 3: Momentum Conservation', 'todo', '#949bae'],
        ['Unit 4 Synthesis Draft', 'submitted', '#4ade80'],
        ['Worksheet 2: Chain Rule', 'returned', '#818cf8'],
      ];
      const selIdx = p < 0.28 ? 0 : p < 0.52 ? 1 : 0;
      rows.forEach(([title, badge, bcol], i) => {
        const ry = py + (26 + i * 38) * uScale;
        if (i === selIdx) {
          roundRect(ctx, lx + 8 * uScale, ry - 15 * uScale, lw - 16 * uScale, 25 * uScale, 5 * uScale);
          ctx.fillStyle = '#1c1e26';
          ctx.fill();
          ctx.fillStyle = '#f2f4f8';
          ctx.font = `700 ${Math.round(12.5 * uScale)}px ${MONO}`;
          ctx.fillText(`▎ ${title.slice(0, 21)}`, lx + 14 * uScale, ry);
        } else {
          ctx.fillStyle = '#949bae';
          ctx.font = `400 ${Math.round(12.5 * uScale)}px ${MONO}`;
          ctx.fillText(`  ${title.slice(0, 21)}`, lx + 14 * uScale, ry);
        }
        ctx.textAlign = 'right';
        ctx.fillStyle = bcol;
        ctx.font = `600 ${Math.round(10.5 * uScale)}px ${MONO}`;
        ctx.fillText(badge, lx + lw - 14 * uScale, ry);
        ctx.textAlign = 'left';
      });

      // Detail / What-If Bezier Sparkline Pane
      const dx = lx + lw + 10 * uScale;
      roundRect(ctx, dx, py, dw, ph, 10 * uScale);
      ctx.strokeStyle = '#383c4c';
      ctx.stroke();

      if (p >= 0.54 && p < 0.80) {
        const wt = easeOutBack(seg(p, 0.58, 0.72));
        const pct = lerp(91.8, 94.6, clamp(wt));
        ctx.fillStyle = '#818cf8';
        ctx.font = `700 ${Math.round(13.5 * uScale)}px ${MONO}`;
        ctx.fillText('What-If Grade Simulator', dx + 16 * uScale, py + 26 * uScale);

        ctx.fillStyle = '#4ade80';
        ctx.font = `700 ${Math.round(25 * uScale)}px ${SANS}`;
        ctx.fillText(`AP Calculus BC  ${pct.toFixed(1)}%`, dx + 16 * uScale, py + 62 * uScale);

        const sx0 = dx + 18 * uScale;
        const sy0 = py + 150 * uScale;
        const swPlot = dw - 36 * uScale;
        const shPlot = 60 * uScale;
        ctx.beginPath();
        const pts = [0.62, 0.54, 0.68, 0.58, 0.72, lerp(0.64, 0.94, clamp(wt))];
        pts.forEach((v, idx) => {
          const px = sx0 + (idx / (pts.length - 1)) * swPlot;
          const pyPt = sy0 - v * shPlot;
          if (idx === 0) ctx.moveTo(px, pyPt);
          else ctx.lineTo(px, pyPt);
        });
        ctx.strokeStyle = '#4ade80';
        ctx.lineWidth = 2.8 * uScale;
        ctx.stroke();

        ctx.fillStyle = '#d2d2d7';
        ctx.font = `400 ${Math.round(12 * uScale)}px ${MONO}`;
        ctx.fillText('Problem Set 4 override: 20 / 20 (+2.8%)', dx + 16 * uScale, py + 195 * uScale);
      } else {
        const cur = rows[selIdx];
        ctx.fillStyle = '#f2f4f8';
        ctx.font = `700 ${Math.round(14 * uScale)}px ${MONO}`;
        ctx.fillText(cur[0].slice(0, 28), dx + 16 * uScale, py + 28 * uScale);
        ctx.fillStyle = cur[2];
        ctx.font = `600 ${Math.round(12.5 * uScale)}px ${MONO}`;
        ctx.fillText(`Status: ${cur[1]}`, dx + 16 * uScale, py + 54 * uScale);
        ctx.fillStyle = '#949bae';
        ctx.font = `400 ${Math.round(11.5 * uScale)}px ${MONO}`;
        ctx.fillText('s: Turn in via $EDITOR · Ctrl+P: Palette', dx + 16 * uScale, py + 88 * uScale);
      }

      // Floating Ctrl+P Command Palette (0.34 -> 0.54)
      if (p >= 0.34 && p < 0.54) {
        const pt = easeOutBack(seg(p, 0.34, 0.42));
        const pw = 460 * uScale * lerp(0.92, 1.0, pt);
        const phBox = 166 * uScale;
        const px = tx + (tw - pw) / 2;
        const pBoxY = ty + lerp(116, 94, pt) * uScale;
        roundRect(ctx, px, pBoxY, pw, phBox, 12 * uScale);
        ctx.fillStyle = '#101116';
        ctx.fill();
        ctx.strokeStyle = '#818cf8';
        ctx.lineWidth = 2 * uScale;
        ctx.stroke();

        const typed = 'gtc'.slice(0, Math.max(1, Math.ceil(seg(p, 0.38, 0.48) * 3)));
        ctx.fillStyle = '#818cf8';
        ctx.font = `700 ${Math.round(13.5 * uScale)}px ${MONO}`;
        ctx.fillText(`> ${typed}_`, px + 16 * uScale, pBoxY + 30 * uScale);

        roundRect(ctx, px + 12 * uScale, pBoxY + 46 * uScale, pw - 24 * uScale, 28 * uScale, 6 * uScale);
        ctx.fillStyle = '#1c1e26';
        ctx.fill();
        ctx.fillStyle = '#f2f4f8';
        ctx.fillText('▎ Go to    Go to Classes', px + 18 * uScale, pBoxY + 65 * uScale);
        ctx.fillStyle = '#949bae';
        ctx.font = `400 ${Math.round(12.5 * uScale)}px ${MONO}`;
        ctx.fillText('  Action   Open What-If grade simulator', px + 18 * uScale, pBoxY + 100 * uScale);
      }

      // Tactile Keycap sequence + bottom :q bar (0.76 -> 0.90)
      const fy = ty + th - 15 * uScale;
      if (p >= 0.76) {
        const k = seg(p, 0.76, 0.88);
        const cmd = k < 0.33 ? ':' : ':q';
        ctx.fillStyle = '#818cf8';
        ctx.font = `700 ${Math.round(13.5 * uScale)}px ${MONO}`;
        ctx.fillText(`${cmd}_`, bx, fy);

        const keys = [
          { label: 'Esc', active: k >= 0.05 && k < 0.35 },
          { label: ':', active: k >= 0.30 && k < 0.60 },
          { label: 'q', active: k >= 0.55 && k < 0.85 },
          { label: '↵', active: k >= 0.80 },
        ];
        keys.forEach((kp, idx) => {
          const kx = tx + tw / 2 - 104 * uScale + idx * 54 * uScale;
          const ky = ty + th - 88 * uScale + (kp.active ? 3 * uScale : 0);
          roundRect(ctx, kx, ky, 44 * uScale, 36 * uScale, 8 * uScale);
          ctx.fillStyle = kp.active ? '#2997ff' : '#1d1d1f';
          ctx.fill();
          ctx.strokeStyle = kp.active ? '#ffffff' : '#424245';
          ctx.lineWidth = 1.5 * uScale;
          ctx.stroke();
          ctx.textAlign = 'center';
          ctx.fillStyle = '#ffffff';
          ctx.font = `700 ${Math.round(13.5 * uScale)}px ${MONO}`;
          ctx.fillText(kp.label, kx + 22 * uScale, ky + 23 * uScale);
        });
        ctx.textAlign = 'left';
      } else {
        ctx.fillStyle = '#606678';
        ctx.font = `400 ${Math.round(11.5 * uScale)}px ${MONO}`;
        ctx.fillText('Ctrl+P palette · : repl · / filter · n new · s submit · w what-if · q quit', bx, fy);
      }

      ctx.restore();
    }

    // Final iris-collapse emerald pulse ring (0.90 -> 1.00, clean minimal visual behind foreground copy)
    const exitFade = easeOutExpo(seg(p, 0.90, 0.98));
    if (exitFade > 0.01) {
      ctx.save();
      ctx.globalAlpha = exitFade;
      const px = w / 2 + ptr.x * 10;
      const py = h * 0.40 + ptr.y * 6;
      const pulseR = (54 + 8 * Math.sin(timeSec * 3.0)) * scale;

      const pGlow = ctx.createRadialGradient(px, py, 8, px, py, pulseR * 2.4);
      pGlow.addColorStop(0, 'rgba(74, 222, 128, 0.25)');
      pGlow.addColorStop(0.55, 'rgba(74, 222, 128, 0.08)');
      pGlow.addColorStop(1, 'rgba(22, 22, 23, 0)');
      ctx.fillStyle = pGlow;
      ctx.beginPath();
      ctx.arc(px, py, pulseR * 2.4, 0, Math.PI * 2);
      ctx.fill();

      ctx.beginPath();
      ctx.arc(px, py, pulseR, 0, Math.PI * 2);
      ctx.strokeStyle = 'rgba(74, 222, 128, 0.8)';
      ctx.lineWidth = 2 * scale;
      ctx.stroke();

      ctx.textAlign = 'center';
      ctx.font = `700 ${Math.round(28 * scale)}px ${MONO}`;
      ctx.fillStyle = '#4ade80';
      ctx.fillText(':q', px, py + 10 * scale);
      ctx.restore();
    }
  }

  function drawScene(sceneName, state, p, timeSec, pointer) {
    const { ctx, cssW, cssH, dpr } = state;
    ctx.save();
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    if (sceneName === 'hero') {
      drawHeroScene(ctx, cssW, cssH, p, timeSec, pointer);
    } else if (sceneName === 'silicon') {
      drawSiliconScene(ctx, cssW, cssH, p, timeSec, pointer);
    } else {
      drawTuiScene(ctx, cssW, cssH, p, timeSec, pointer);
    }
    ctx.restore();
  }

  window.MerakiMotion = {
    initCanvasStage,
    drawScene,
  };
})();
