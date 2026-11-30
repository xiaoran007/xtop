(() => {
  const root = document.getElementById('xtop-gpu-review');
  const control = name => root.querySelector('[data-control="' + name + '"]');
  const draw = { classic: drawClassic, fleet: drawFleet, jobs: drawWorkloads };
  const sizes = { '80': 24, '120': 30 };
  const intervals = ['0.5s', '1s', '2s', '5s'];
  const state = { gpu: 0, period: 1, pending: 1, underlay: 'overview', blocks: false };
  const stages = [...root.querySelectorAll('section[data-layout]')];
  if (root.clientWidth && root.clientWidth < 820) control('size').value = '80';
  for (const g of GPU_REVIEW.gpus) {
    control('gpu').add(new Option('GPU ' + g.gpu_id + ' · ' + g.short_name, String(g.gpu_id)));
  }
  for (const stage of stages) {
    const machine = document.createElement('div');
    const screen = document.createElement('div');
    machine.className = 'gpu-machine';
    screen.className = 'gpu-screen';
    machine.setAttribute('role', 'group');
    machine.append(screen);
    stage.append(machine);
  }

  function drawDetails(s, g) {
    const split = Math.floor(s.w / 2), top = 7;
    s.box(0, 1, s.w, 6, 'DEVICE DETAILS  /  GPU ' + g.gpu_id);
    s.put(2, 2, g.short_name + '   ' + g.uuid, 'sel');
    s.put(2, 4, 'Driver ' + g.driver_version + '   CUDA ' + g.cuda_version +
      '   Compute capability ' + g.cuda_cc);
    const groups = [
      ['BOARD', [
        ['Utilization', g.utilization + '%'], ['Power', g.power_usage + ' / ' + g.power_limit + ' W'],
        ['Temperature', g.temperature + '°C'], ['Fan', g.fan_speed + '% / ' + g.fan_speed_rpm + ' RPM'],
        ['Power state', g.p_state], ['Graphics clock', g.graphics_clock_mhz + ' MHz'],
        ['SM clock', g.sm_clock_mhz + ' MHz'], ['Memory clock', g.memory_clock_mhz + ' MHz'],
      ]],
      ['MEMORY / PCIe', [
        ['VRAM used', fmtGiB(g.memory_used) + ' GiB'], ['VRAM free', fmtGiB(g.memory_free) + ' GiB'],
        ['VRAM capacity', fmtGiB(g.memory_total) + ' GiB'], ['PCIe link', g.pcie_gen + ' ' + g.pcie_link_width],
        ['PCIe RX / TX', (g.pcie_rx_kbps / 1024).toFixed(1) + ' / ' +
          (g.pcie_tx_kbps / 1024).toFixed(1) + ' MiB/s'],
        ['ECC errors', g.ecc_errors], ['Performance cap', g.performance_cap], ['Host uptime', g.uptime],
      ]],
    ];
    groups.forEach(([name, fields], i) => {
      const x = i * split;
      s.box(x, top, split, s.h - 1 - top, name);
      fields.forEach(([label, value], j) => {
        const y = top + 2 + Math.floor(j * (s.h >= 30 ? 2.15 : 1.55));
        s.put(x + 2, y, label, 'muted');
        s.right(x + split - 3, y, value);
      });
    });
  }

  function drawProcessDetails(s, g) {
    const rows = jobsFor(g).sort((a, b) => b.used_memory_mb - a.used_memory_mb);
    const h = rows.length + 3;
    drawJobs(s, 0, 1, s.w, h, rows, 'MY PROCESSES  /  ' + GPU_REVIEW.user + '  /  GPU ' + g.gpu_id);
    const y = h + 1;
    s.box(0, y, s.w, s.h - y - 1, 'COMMAND DETAILS  /  ' + g.short_name);
    rows.forEach((job, i) => {
      const start = y + 2 + i * 4;
      s.put(2, start, 'PID ' + job.pid + '   ' + job.name + '   ' + job.process_type, 'sel');
      s.right(s.w - 3, start, fmtGiB(job.used_memory_mb) + ' GiB', 'gold');
      s.put(2, start + 1, job.command_summary);
    });
  }

  function drawMenu(s) {
    const w = 39, h = 9;
    const x = Math.floor((s.w - w) / 2), y = Math.floor((s.h - h) / 2);
    for (let row = y; row < y + h; row++) s.put(x, row, ' '.repeat(w));
    s.box(x, y, w, h, 'REFRESH INTERVAL', true);
    intervals.forEach((period, i) => {
      s.put(x + 3, y + 2 + i, (state.pending === i ? '▸ ' : '  ') + period,
        state.pending === i ? 'sel' : 'fg');
      if (i === state.period) s.right(x + w - 4, y + 2 + i, 'current', 'muted');
    });
    s.put(x + 3, y + h - 2, '↑↓ choose   Enter apply   Esc back', 'muted');
  }

  function render() {
    const cols = control('size').value, page = control('page').value;
    const g = GPU_REVIEW.gpus[state.gpu];
    root.dataset.cols = cols;
    control('gpu').value = String(state.gpu);
    control('period').value = String(state.pending);
    root.querySelector('.gpu-periods').hidden = page !== 'refresh';
    for (const stage of stages) {
      const layout = stage.dataset.layout;
      const s = new ReviewScreen(Number(cols), sizes[cols], state.blocks);
      if (control('variant')) stage.hidden = control('variant').value !== layout;
      s.put(1, 0, 'xtop', 'cyan');
      s.put(7, 0, 'NVIDIA  /  GPU ' + g.gpu_id + '  ' + g.short_name);
      s.right(s.w - 2, 0, 'MOCK SNAPSHOT  ·  ' + intervals[state.period], 'muted');
      const content = page === 'refresh' ? state.underlay : page;
      if (content === 'details') drawDetails(s, g);
      else if (content === 'processes') drawProcessDetails(s, g);
      else draw[layout](s, g);
      if (page === 'refresh') drawMenu(s);
      s.put(1, s.h - 1, s.w === 80
        ? '[1–4] GPU   [g] Overview  [d] Device  [p] Processes  [r] Refresh  [s] Graph'
        : '[1–4] Select GPU     [g] Overview     [d] Device details     [p] My processes     [r] Refresh     [s] Graph style', 'muted');
      const machine = stage.querySelector('.gpu-machine');
      machine.setAttribute('aria-label', stage.getAttribute('aria-label') + ', ' + cols + ' × ' + sizes[cols] +
        ', GPU ' + g.gpu_id + ', ' + g.utilization + '% utilization, ' + fmtGiB(g.memory_used) + ' GiB VRAM');
      s.render(machine.firstElementChild);
    }
  }

  function switchPage(page) {
    if (page === 'refresh') state.pending = state.period;
    else state.underlay = page;
    control('page').value = page;
    render();
  }

  function finishMenu(apply) {
    if (apply) state.period = state.pending;
    switchPage(state.underlay);
  }

  control('page').addEventListener('change', () => switchPage(control('page').value));
  control('gpu').addEventListener('change', () => { state.gpu = Number(control('gpu').value); render(); });
  control('size').addEventListener('change', render);
  control('variant')?.addEventListener('change', render);
  control('period').addEventListener('change', () => { state.pending = Number(control('period').value); render(); });
  control('apply').addEventListener('click', () => finishMenu(true));
  control('cancel').addEventListener('click', () => finishMenu(false));

  document.addEventListener('keydown', e => {
    if (e.altKey || e.metaKey || e.ctrlKey || e.target.closest('input, textarea, select, button, [contenteditable=true]')) return;
    const key = e.key;
    if (control('page').value === 'refresh') {
      if (key === 'Enter') finishMenu(true);
      else if (key === 'Escape' || key === 'r') finishMenu(false);
      else if (key === 'ArrowUp' || key === 'ArrowDown') {
        state.pending = Math.max(0, Math.min(intervals.length - 1, state.pending + (key === 'ArrowUp' ? -1 : 1)));
        render();
      } else return;
    } else if ('gdpr'.includes(key) && key.length === 1) {
      switchPage({ g: 'overview', d: 'details', p: 'processes', r: 'refresh' }[key]);
    } else if (key === 's') {
      state.blocks = !state.blocks;
      render();
    } else if (/^[1-4]$/.test(key) || ['ArrowLeft', 'ArrowRight', 'j', 'k'].includes(key)) {
      const count = GPU_REVIEW.gpus.length;
      state.gpu = /^[1-4]$/.test(key) ? Number(key) - 1 :
        (state.gpu + (['ArrowLeft', 'k'].includes(key) ? -1 : 1) + count) % count;
      render();
    } else return;
    e.preventDefault();
  });
  render();
})();
