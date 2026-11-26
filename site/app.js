(() => {
  const prefersReduced =
    window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches;

  function clamp01(v) {
    return Math.max(0, Math.min(1, v));
  }

  const PLAY_SVG = '<svg viewBox="0 0 16 16" width="12" height="12" aria-hidden="true"><polygon points="4,2 14,8 4,14" fill="currentColor"/></svg>';
  const PAUSE_SVG = '<svg viewBox="0 0 16 16" width="12" height="12" aria-hidden="true"><rect x="3" y="2" width="3.5" height="12" fill="currentColor"/><rect x="9.5" y="2" width="3.5" height="12" fill="currentColor"/></svg>';

  // =========================================================================
  // 1. 2× HiDPI Full-Bleed Ambient Canvas + Scroll-Scrubbed Engine
  // =========================================================================
  const heroSection = document.getElementById('overview');
  const heroCanvas = document.querySelector('.hero-ambient-canvas');
  const interludeSection = document.getElementById('kinetic-interlude');
  const motionApi = window.MerakiMotion;

  let rafId = null;
  let lastTs = performance.now();
  let heroCanvasState = null;
  let heroP = 0;
  let heroLastDrawnP = -1;
  const heroPointer = { x: 0, y: 0, tx: 0, ty: 0 };
  let chapters = [];

  function scheduleTick() {
    if (rafId == null) {
      rafId = requestAnimationFrame(tick);
    }
  }

  if (heroCanvas && motionApi) {
    heroCanvasState = motionApi.initCanvasStage(heroCanvas, () => {
      heroLastDrawnP = -1;
      scheduleTick();
    });
  }

  if (heroSection) {
    heroSection.addEventListener('pointermove', (e) => {
      const r = heroSection.getBoundingClientRect();
      if (r.width <= 0 || r.height <= 0) return;
      heroPointer.tx = ((e.clientX - r.left) / r.width - 0.5) * 2;
      heroPointer.ty = ((e.clientY - r.top) / r.height - 0.5) * 2;
      scheduleTick();
    });
    heroSection.addEventListener('pointerleave', () => {
      heroPointer.tx = 0;
      heroPointer.ty = 0;
      scheduleTick();
    });
  }

  chapters = Array.from(document.querySelectorAll('.scroll-chapter')).map((section) => {
    const canvas = section.querySelector('.motion-canvas');
    const video = section.querySelector('.scrub-video');
    const beats = Array.from(section.querySelectorAll('.beat-copy'));
    const togglePlayBtn = section.querySelector('[data-toggle-play]');

    const ch = {
      section,
      canvas,
      video,
      beats,
      togglePlayBtn,
      sceneName: canvas ? canvas.dataset.scene : 'silicon',
      canvasState: null,
      mode: canvas && motionApi ? 'canvas' : 'video',
      autoplay: false,
      targetP: 0,
      smoothP: 0,
      pointer: { x: 0, y: 0, tx: 0, ty: 0 },
      primed: false,
      lastDrawnP: -1,
    };

    if (canvas && motionApi) {
      ch.canvasState = motionApi.initCanvasStage(canvas, () => {
        ch.lastDrawnP = -1;
        scheduleTick();
      });
    } else if (video) {
      ch.mode = 'video';
      if (canvas) canvas.hidden = true;
      video.hidden = false;
    }

    section.addEventListener('pointermove', (e) => {
      const r = section.getBoundingClientRect();
      if (r.width <= 0 || r.height <= 0) return;
      ch.pointer.tx = ((e.clientX - r.left) / r.width - 0.5) * 2;
      ch.pointer.ty = ((e.clientY - r.top) / r.height - 0.5) * 2;
      scheduleTick();
    });
    section.addEventListener('pointerleave', () => {
      ch.pointer.tx = 0;
      ch.pointer.ty = 0;
      scheduleTick();
    });

    if (video) {
      if (prefersReduced) {
        video.controls = true;
      }
      video.addEventListener('loadedmetadata', () => {
        if (!ch.primed && video.duration > 0) {
          ch.primed = true;
          video.currentTime = 0.01;
        }
      });
    }

    if (togglePlayBtn) {
      togglePlayBtn.addEventListener('click', () => {
        ch.autoplay = !ch.autoplay;
        togglePlayBtn.classList.toggle('is-playing', ch.autoplay);
        togglePlayBtn.innerHTML = ch.autoplay ? PAUSE_SVG : PLAY_SVG;
        if (ch.mode === 'video' && video) {
          if (ch.autoplay) {
            video.loop = true;
            video.play().catch(() => {});
          } else {
            video.pause();
          }
        }
        scheduleTick();
      });
    }

    return ch;
  });

  function tick(now) {
    rafId = null;
    const dt = Math.min(0.05, Math.max(0.001, (now - lastTs) / 1000));
    lastTs = now;
    const timeSec = now / 1000;

    const doc = document.documentElement;
    const maxScroll = Math.max(1, doc.scrollHeight - window.innerHeight);
    const pageProgress = clamp01(window.scrollY / maxScroll);
    doc.style.setProperty('--page-progress', pageProgress.toFixed(4));

    let keepTicking = false;

    if (heroSection) {
      const hr = heroSection.getBoundingClientRect();
      if (!prefersReduced) {
        heroP = clamp01(-hr.top / Math.max(1, hr.height * 0.75));
        heroSection.style.setProperty('--hero-p', heroP.toFixed(4));
      }
      const hdx = heroPointer.tx - heroPointer.x;
      const hdy = heroPointer.ty - heroPointer.y;
      if (Math.abs(hdx) > 0.002 || Math.abs(hdy) > 0.002) {
        heroPointer.x += hdx * 0.14;
        heroPointer.y += hdy * 0.14;
        keepTicking = true;
      }
      const heroOnScreen = hr.bottom > 0 && hr.top < window.innerHeight;
      if (heroCanvasState && motionApi && (heroOnScreen || heroLastDrawnP < 0)) {
        if (heroOnScreen && !prefersReduced) {
          keepTicking = true;
        }
        if (Math.abs(heroP - heroLastDrawnP) > 0.0005 || heroOnScreen || heroLastDrawnP < 0) {
          motionApi.drawScene('hero', heroCanvasState, heroP, timeSec, heroPointer);
          heroLastDrawnP = heroP;
        }
      }
    }

    if (interludeSection && !prefersReduced) {
      const ir = interludeSection.getBoundingClientRect();
      const total = window.innerHeight + interludeSection.offsetHeight;
      const ip = clamp01((window.innerHeight - ir.top) / Math.max(1, total));
      interludeSection.style.setProperty('--interlude-p', ip.toFixed(4));
    }

    chapters.forEach((ch) => {
      const rect = ch.section.getBoundingClientRect();
      const scrollable = Math.max(1, ch.section.offsetHeight - window.innerHeight);
      const scrollP = prefersReduced ? 0.35 : clamp01(-rect.top / scrollable);

      const pdx = ch.pointer.tx - ch.pointer.x;
      const pdy = ch.pointer.ty - ch.pointer.y;
      if (Math.abs(pdx) > 0.002 || Math.abs(pdy) > 0.002) {
        ch.pointer.x += pdx * 0.14;
        ch.pointer.y += pdy * 0.14;
        keepTicking = true;
      }

      if (ch.autoplay) {
        ch.smoothP = (ch.smoothP + dt * 0.16) % 1;
        keepTicking = true;
      } else {
        ch.targetP = scrollP;
        const diff = ch.targetP - ch.smoothP;
        if (Math.abs(diff) > 0.0008) {
          ch.smoothP += diff * 0.16;
          keepTicking = true;
        } else {
          ch.smoothP = ch.targetP;
        }
      }

      const activeP = ch.mode === 'video' && ch.autoplay && ch.video && ch.video.duration
        ? ch.video.currentTime / ch.video.duration
        : ch.smoothP;

      ch.section.style.setProperty('--chapter-p', activeP.toFixed(4));

      ch.beats.forEach((copyEl) => {
        const start = Number(copyEl.dataset.beatStart || 0);
        const end = Number(copyEl.dataset.beatEnd || 1);
        const active = activeP >= start && activeP < end;
        const past = activeP >= end;
        copyEl.classList.toggle('is-active', active);
        copyEl.classList.toggle('is-past', past);
      });

      if (ch.mode === 'canvas' && ch.canvasState && motionApi) {
        const onScreen = rect.bottom > 0 && rect.top < window.innerHeight;
        if (onScreen && !prefersReduced) {
          keepTicking = true;
        }
        if (Math.abs(activeP - ch.lastDrawnP) > 0.0005 || onScreen || ch.lastDrawnP < 0) {
          motionApi.drawScene(ch.sceneName, ch.canvasState, activeP, timeSec, ch.pointer);
          ch.lastDrawnP = activeP;
        }
      } else if (!prefersReduced && !ch.autoplay && ch.video && Number.isFinite(ch.video.duration) && ch.video.duration > 0) {
        const targetTime = scrollP * (ch.video.duration - 0.04);
        const vdiff = targetTime - ch.video.currentTime;
        if (Math.abs(vdiff) > 0.008) {
          ch.video.currentTime += vdiff * 0.16;
          keepTicking = true;
        }
      }
    });

    if (keepTicking) {
      scheduleTick();
    }
  }

  window.addEventListener('scroll', scheduleTick, { passive: true });
  window.addEventListener('resize', scheduleTick, { passive: true });
  scheduleTick();

  // =========================================================================
  // 2. Interactive Browser TUI Simulator (Tabs, Themes, Ctrl+P, :q)
  // =========================================================================
  const DATA = {
    overview: {
      title: 'Overview (4)',
      rows: [
        {
          id: 'pset4',
          label: 'Problem Set 4: Related Rates',
          badge: '2026-12-02',
          tone: 'accent',
          heading: 'Problem Set 4: Related Rates',
          meta: 'AP Calculus BC · Due 2026-12-02 · 20 pts · online',
          body: 'Problems 1–12, show your work. Upload a PDF or type your solutions in $EDITOR.',
          note: 'Status: draft saved locally (428 chars) · Press `s` to turn in',
        },
        {
          id: 'lab3',
          label: 'Lab 3: Momentum Conservation',
          badge: '2026-12-04',
          tone: 'accent',
          heading: 'Lab 3: Momentum Conservation',
          meta: 'AP Physics 1 · Due 2026-12-04 · 30 pts · online',
          body: 'Include uncertainty propagation for all three collision trials.',
          note: 'Status: not started · Press `s` to open Turn-in modal',
        },
        {
          id: 'essay',
          label: 'Unit 4 Synthesis Draft',
          badge: 'submitted',
          tone: 'good',
          heading: 'Unit 4 Synthesis Draft',
          meta: 'AP English Lang · 50 pts · online',
          body: 'Turned in 2 days early from a 14 MB Rust binary over SSH.',
          note: 'Submission status: submitted · 0 Chromium tabs harmed',
        },
        {
          id: 'quiz5',
          label: 'Quiz 5: Implicit Differentiation',
          badge: '2026-12-06',
          tone: 'warn',
          heading: 'Quiz 5: Implicit Differentiation',
          meta: 'AP Calculus BC · 20 min · multiple choice',
          body: 'Load questions directly via seroval server function and submit answers from the TUI.',
          note: 'Press `n` on Files & Quiz to launch Quiz Taker',
        },
      ],
    },
    classes: {
      title: 'Classes (4)',
      rows: [
        {
          id: 'calc',
          label: 'AP Calculus BC',
          badge: '94.2%',
          tone: 'good',
          heading: 'AP Calculus BC',
          meta: 'Teacher: Harry Y. · Room: 118 · Term: Fall 2026',
          body: 'Weighted categories: Homework 20% · Quizzes 30% · Tests 50%.',
          note: 'Categories: Homework 96.0% · Quizzes 91.5% · Tests 95.0% · Press `w` for What-If',
        },
        {
          id: 'phys',
          label: 'AP Physics 1',
          badge: '91.8%',
          tone: 'good',
          heading: 'AP Physics 1',
          meta: 'Teacher: Ada L. · Room: 204 · Term: Fall 2026',
          body: 'Current projection: 90%+ target guaranteed even at 78% average on remaining work.',
          note: 'Unweighted scale contribution: 3.7 GPA points (A-)',
        },
        {
          id: 'eng',
          label: 'AP English Language',
          badge: '95.1%',
          tone: 'good',
          heading: 'AP English Language',
          meta: 'Teacher: Maya R. · Room: 109 · Term: Fall 2026',
          body: 'Recent annotation: "+1 strong thesis transition" on Synthesis Essay.',
          note: '2 teacher annotations anchored in Detail pane',
        },
        {
          id: 'cs',
          label: 'Systems & Compilers',
          badge: '98.0%',
          tone: 'good',
          heading: 'Systems & Compilers',
          meta: 'Teacher: Ken T. · Room: 301 · Term: Fall 2026',
          body: 'Wait, you wrote a Rust TUI to check your Systems homework? Extra credit.',
          note: 'No Chromium helpers detected.',
        },
      ],
    },
    assignments: {
      title: 'Assignments (4)',
      rows: [
        {
          id: 'pset4',
          label: 'Problem Set 4: Related Rates',
          badge: 'draft',
          tone: 'warn',
          heading: 'Problem Set 4: Related Rates',
          meta: 'AP Calculus BC · Due 2026-12-02 · 20 pts',
          body: 'Conditional draft sync only patches rows where status=eq.draft so turned-in work is never clobbered.',
          note: 'Press `s` to edit in $EDITOR or attach a file (<= 25 MiB)',
        },
        {
          id: 'ws2',
          label: 'Worksheet 2: Chain Rule',
          badge: 'returned',
          tone: 'accent',
          heading: 'Worksheet 2: Chain Rule',
          meta: 'AP Calculus BC · 18.0 / 20.0 (90%)',
          body: 'Nice work on #7 — watch your signs on #4.',
          note: 'Locked by teacher (status: returned)',
        },
        {
          id: 'lab3',
          label: 'Lab 3: Momentum Conservation',
          badge: 'todo',
          tone: 'muted',
          heading: 'Lab 3: Momentum Conservation',
          meta: 'AP Physics 1 · Due 2026-12-04 · 30 pts',
          body: 'Attach CSV + PDF lab report directly from CLI: `meraki assignments submit "Lab 3" --file report.pdf`.',
          note: 'Not started',
        },
        {
          id: 'essay',
          label: 'Unit 4 Synthesis Draft',
          badge: 'submitted',
          tone: 'good',
          heading: 'Unit 4 Synthesis Draft',
          meta: 'AP English Language · 50 pts',
          body: 'Submitted cleanly without opening Chrome once.',
          note: 'Status: submitted',
        },
      ],
    },
    grades: {
      title: 'Grades (3)',
      rows: [
        {
          id: 'g1',
          label: 'Midterm Free Response',
          badge: '48.0/50 (96%)',
          tone: 'good',
          heading: 'Midterm Free Response',
          meta: 'AP Calculus BC · Updated 2026-11-24',
          body: 'Clean implicit step on #3.',
          note: 'Counted toward Tests (50% weight)',
        },
        {
          id: 'g2',
          label: 'Worksheet 2: Chain Rule',
          badge: '18.0/20 (90%)',
          tone: 'good',
          heading: 'Worksheet 2: Chain Rule',
          meta: 'AP Calculus BC · Updated 2026-11-20',
          body: 'Watch your signs on #4.',
          note: 'Scale: standard (90% -> A-)',
        },
        {
          id: 'g3',
          label: 'Lab 2: Kinematics',
          badge: '24.5/30 (82%)',
          tone: 'warn',
          heading: 'Lab 2: Kinematics',
          meta: 'AP Physics 1 · Updated 2026-11-18',
          body: 'Missing error bar labels on graph 2.',
          note: 'Press `w` or run `:whatif` to simulate impact',
        },
      ],
    },
    messages: {
      title: 'Messages (2)',
      rows: [
        {
          id: 'm1',
          label: 'Harry Y.',
          badge: 'unread',
          tone: 'warn',
          heading: 'Thread with Harry Y.',
          meta: 'AP Calculus BC · Press `n` to reply · `m` to mark read',
          body: 'You: Is #9 supposed to use implicit differentiation?\nHarry Y.: Yes — differentiate both sides with respect to t.',
          note: 'Sending from meraki-cli also fires notifyMessageRecipient automatically.',
        },
        {
          id: 'm2',
          label: 'Ada L.',
          badge: '2026-11-25',
          tone: 'muted',
          heading: 'Thread with Ada L.',
          meta: 'AP Physics 1',
          body: 'Lab 3 data sheets are uploaded in Files & Quiz.',
          note: 'Press `d` in Files to download via signed URL',
        },
      ],
    },
  };

  const PALETTE_ITEMS = [
    { cat: 'Action', label: 'Refresh data from Meraki', tab: 'overview' },
    { cat: 'Go to', label: 'Go to Classes', tab: 'classes' },
    { cat: 'Go to', label: 'Go to Assignments', tab: 'assignments' },
    { cat: 'Go to', label: 'Go to Grades & Analytics', tab: 'grades' },
    { cat: 'Go to', label: 'Go to Messages', tab: 'messages' },
    { cat: 'View', label: 'Switch theme -> paper', theme: 'paper' },
    { cat: 'View', label: 'Switch theme -> mono', theme: 'mono' },
    { cat: 'View', label: 'Switch theme -> default', theme: 'default' },
  ];

  const INSTALL_SNIPPETS = {
    linux: 'curl -fsSL https://github.com/Earth1283/meraki-cli/releases/download/nightly/meraki-linux-x86_64.tar.gz | tar -xz && ./meraki --help',
    macos: 'curl -fsSL https://github.com/Earth1283/meraki-cli/releases/download/nightly/meraki-macos-arm64.tar.gz | tar -xz && ./meraki --help',
    cargo: 'cargo install --git https://github.com/Earth1283/meraki-cli',
    headless: 'meraki config set auth.backend encrypted-file && meraki auth login && meraki',
  };

  let currentTab = 'overview';
  let selectedIdx = 0;

  const showcase = document.getElementById('tui-simulator');
  const listTitle = document.getElementById('tui-list-title');
  const rowsEl = document.getElementById('tui-rows');
  const detailEl = document.getElementById('tui-detail-body');
  const drawerEl = document.getElementById('tui-repl-drawer');
  const replLog = document.getElementById('tui-repl-log');
  const replForm = document.getElementById('tui-repl-form');
  const replInput = document.getElementById('tui-repl-input');
  const toastEl = document.getElementById('tui-toast');
  const paletteOverlay = document.getElementById('tui-palette-overlay');
  const paletteInput = document.getElementById('tui-palette-input');
  const paletteList = document.getElementById('tui-palette-list');
  const quitOverlay = document.getElementById('tui-quit-overlay');

  function showToast(msg) {
    if (!toastEl) return;
    toastEl.textContent = msg;
    toastEl.hidden = false;
    setTimeout(() => {
      toastEl.hidden = true;
    }, 3200);
  }

  function renderTui() {
    if (!listTitle || !rowsEl || !detailEl) return;
    const view = DATA[currentTab] || DATA.overview;
    if (selectedIdx >= view.rows.length) selectedIdx = 0;
    listTitle.textContent = view.title;

    document.querySelectorAll('.tui-tab').forEach((btn) => {
      const active = btn.dataset.tab === currentTab;
      btn.classList.toggle('is-active', active);
      btn.firstElementChild.textContent = active ? '▎' : ' ';
    });

    rowsEl.innerHTML = '';
    view.rows.forEach((r, idx) => {
      const li = document.createElement('li');
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'tui-row-btn' + (idx === selectedIdx ? ' is-active' : '');
      const prefix = idx === selectedIdx ? '▎ ' : '  ';
      const spanLeft = document.createElement('span');
      spanLeft.textContent = prefix + r.label;
      const spanRight = document.createElement('span');
      spanRight.className = 'tui-badge-' + r.tone;
      spanRight.textContent = r.badge;
      btn.appendChild(spanLeft);
      btn.appendChild(spanRight);
      btn.addEventListener('click', () => {
        selectedIdx = idx;
        renderTui();
      });
      li.appendChild(btn);
      rowsEl.appendChild(li);
    });

    const cur = view.rows[selectedIdx];
    if (cur) {
      detailEl.innerHTML = '';
      const h4 = document.createElement('h4');
      h4.textContent = cur.heading;
      const meta = document.createElement('div');
      meta.className = 'tui-detail-meta';
      meta.textContent = cur.meta;
      const body = document.createElement('div');
      body.style.whiteSpace = 'pre-line';
      body.textContent = cur.body;
      const note = document.createElement('div');
      note.className = 'tui-detail-note';
      note.textContent = cur.note;
      detailEl.append(h4, meta, body, note);
    }
  }

  function setTheme(name) {
    if (!showcase) return;
    showcase.dataset.theme = name;
    document.querySelectorAll('[data-tui-theme]').forEach((b) => {
      b.classList.toggle('is-active', b.dataset.tuiTheme === name);
    });
    showToast('Theme: ' + name);
  }

  document.querySelectorAll('.tui-tab').forEach((btn) => {
    btn.addEventListener('click', () => {
      currentTab = btn.dataset.tab;
      selectedIdx = 0;
      renderTui();
    });
  });

  document.querySelectorAll('[data-tui-theme]').forEach((btn) => {
    btn.addEventListener('click', () => setTheme(btn.dataset.tuiTheme));
  });

  function renderPalette(q) {
    const query = q.trim().toLowerCase();
    paletteList.innerHTML = '';
    PALETTE_ITEMS.filter((it) => !query || (it.cat + ' ' + it.label).toLowerCase().includes(query)).forEach((it) => {
      const li = document.createElement('li');
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'tui-palette-item';
      const left = document.createElement('span');
      left.textContent = `${it.cat.padEnd(8, ' ')} ${it.label}`;
      btn.appendChild(left);
      btn.addEventListener('click', () => {
        paletteOverlay.hidden = true;
        if (it.tab) {
          currentTab = it.tab;
          selectedIdx = 0;
          renderTui();
        } else if (it.theme) {
          setTheme(it.theme);
        }
      });
      li.appendChild(btn);
      paletteList.appendChild(li);
    });
  }

  const openPaletteBtn = document.getElementById('open-palette-btn');
  if (openPaletteBtn) {
    openPaletteBtn.addEventListener('click', () => {
      paletteOverlay.hidden = !paletteOverlay.hidden;
      if (!paletteOverlay.hidden) {
        paletteInput.value = '';
        renderPalette('');
        paletteInput.focus();
      }
    });
  }

  if (paletteInput) {
    paletteInput.addEventListener('input', () => renderPalette(paletteInput.value));
    paletteInput.addEventListener('keydown', (e) => {
      if (e.key === 'Escape') paletteOverlay.hidden = true;
    });
  }

  if (paletteOverlay) {
    paletteOverlay.addEventListener('click', (e) => {
      if (e.target === paletteOverlay) paletteOverlay.hidden = true;
    });
  }

  if (replForm) {
    replForm.addEventListener('submit', (e) => {
      e.preventDefault();
      const raw = replInput.value.trim().replace(/^:/, '');
      replInput.value = '';
      if (!raw) return;
      const [cmd, ...rest] = raw.split(/\s+/);
      const low = cmd.toLowerCase();
      if (low === 'q' || low === 'quit') {
        quitOverlay.hidden = false;
        return;
      }
      if (low === 'clear') {
        drawerEl.hidden = true;
        return;
      }
      if (low === 'theme' && ['default', 'paper', 'mono'].includes((rest[0] || '').toLowerCase())) {
        setTheme(rest[0].toLowerCase());
        return;
      }
      if (low === 'goto' && DATA[rest[0]]) {
        currentTab = rest[0];
        selectedIdx = 0;
        renderTui();
        return;
      }
      drawerEl.hidden = false;
      if (low === 'help') {
        replLog.textContent = 'Commands: help · gpa · theme <default|paper|mono> · goto <overview|classes|assignments|grades|messages> · checkin <1-5> · clear · q';
      } else if (low === 'gpa') {
        replLog.textContent = 'Overall (standard): 93.4% (A) | Unweighted GPA: 3.880 (4 classes)';
      } else if (low === 'checkin') {
        const mood = rest[0] || '5';
        replLog.textContent = `Checked in (mood ${mood}/5 today) — zero Chromium instances spawned.`;
      } else {
        replLog.textContent = `Executed :${raw} (try :help, :gpa, :theme paper, :checkin 5, or :q)`;
      }
    });
  }

  const reopenBtn = document.getElementById('reopen-tui-btn');
  if (reopenBtn) {
    reopenBtn.addEventListener('click', () => {
      quitOverlay.hidden = true;
      showToast('TUI relaunched');
    });
  }

  // Install method tabs + copy
  const installCode = document.getElementById('install-code');
  const copyBtn = document.getElementById('copy-install-btn');
  document.querySelectorAll('.install-tab').forEach((tab) => {
    tab.addEventListener('click', () => {
      document.querySelectorAll('.install-tab').forEach((t) => t.classList.remove('is-active'));
      tab.classList.add('is-active');
      if (installCode) {
        installCode.textContent = INSTALL_SNIPPETS[tab.dataset.install] || INSTALL_SNIPPETS.linux;
      }
    });
  });

  if (copyBtn && installCode) {
    copyBtn.addEventListener('click', async () => {
      try {
        await navigator.clipboard.writeText(installCode.textContent);
        copyBtn.textContent = 'Copied';
      } catch {
        copyBtn.textContent = 'Select & copy';
      }
      setTimeout(() => {
        copyBtn.textContent = 'Copy';
      }, 1800);
    });
  }

  // Scroll reveals
  const reveals = document.querySelectorAll('.reveal');
  if ('IntersectionObserver' in window) {
    const io = new IntersectionObserver(
      (entries) => {
        entries.forEach((entry) => {
          if (entry.isIntersecting) {
            entry.target.classList.add('is-visible');
            io.unobserve(entry.target);
          }
        });
      },
      { threshold: 0.1 }
    );
    reveals.forEach((el) => io.observe(el));
  } else {
    reveals.forEach((el) => el.classList.add('is-visible'));
  }

  renderTui();
})();
