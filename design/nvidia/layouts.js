function drawClassic(s, gpu) {
  const wide = s.w >= 100;
  const overviewHeight = wide ? 7 : 6;
  const cards = GPU_REVIEW.gpus;
  s.box(0, 1, s.w, overviewHeight, 'OVERVIEW  GPU SWITCHER');
  for (const [index, card] of cards.entries()) {
    const start = 1 + Math.floor((s.w - 2) * index / cards.length);
    const end = 1 + Math.floor((s.w - 2) * (index + 1) / cards.length);
    const width = end - start;
    const selected = card.gpu_id === gpu.gpu_id;
    const name = (selected ? '▸ ' : '') + 'GPU ' + card.gpu_id;
    s.box(start, 2, width, overviewHeight - 2,
      wide ? name + '  ' + card.short_name : name, selected);
    if (wide) {
      s.put(start + 2, 3, 'Busy', 'muted');
      s.right(end - 3, 3, card.utilization + '%', 'cyan');
      s.spark(start + 2, 4, width - 4, card.history.util, 100, 'cyan');
    } else {
      s.put(start + 2, 3, 'GPU', 'muted');
      s.spark(start + 6, 3, width - 13, card.history.util, 100, 'cyan');
      s.right(end - 3, 3, card.utilization + '%', 'cyan');
    }
    const memoryRow = wide ? 5 : 4;
    s.put(start + 2, memoryRow, 'VRAM', 'muted');
    s.right(end - 3, memoryRow,
      fmtGiB(card.memory_used) + '/' + card.memory_total / 1024 + (wide ? ' GiB' : 'G'), 'gold');
  }

  const leftWidth = wide ? 78 : 51;
  const bodyY = 1 + overviewHeight;
  const jobsHeight = wide ? 7 : 6;
  const jobsY = s.h - 1 - jobsHeight;
  const bodyHeight = jobsY - bodyY;
  s.box(0, bodyY, leftWidth, bodyHeight, 'HISTORY  GPU ' + gpu.gpu_id + '  /  60s');
  const cellWidth = Math.floor((leftWidth - 6) / 2);
  const plotHeight = Math.floor((bodyHeight - 3) / 2) - 1;
  const history = [
    ['Utilization', 'util', gpu.utilization + '%', 100, 'cyan'],
    ['VRAM used', 'vram', fmtGiB(gpu.memory_used) + ' GiB', gpu.memory_total, 'gold'],
    ['Power', 'power', Math.round(gpu.power_usage) + ' W', gpu.power_limit, 'pink'],
    ['Temperature', 'temp', gpu.temperature + '°C', 100, 'green']
  ];
  for (const [index, [label, key, value, ceiling, color]] of history.entries()) {
    const x = index % 2 === 0 ? 2 : leftWidth - cellWidth - 2;
    const y = bodyY + 1 + Math.floor(index / 2) * (plotHeight + 2);
    s.put(x, y, label);
    s.right(x + cellWidth - 1, y, value, color);
    s.plot(x, y + 1, cellWidth, plotHeight, gpu.history[key], ceiling, color);
    if (index >= 2) {
      s.put(x, jobsY - 2, '−60s', 'muted');
      s.right(x + cellWidth - 1, jobsY - 2, 'now', 'muted');
    }
  }

  s.box(leftWidth, bodyY, s.w - leftWidth, bodyHeight, 'DEVICE  GPU ' + gpu.gpu_id);
  const left = leftWidth + 2;
  const right = s.w - 3;
  let row = bodyY + 1;
  s.put(left, row++, gpu.short_name, 'sel');
  if (wide) s.put(left, row++, gpu.uuid, 'muted');
  const details = [
    [wide ? 'Driver / CUDA' : 'Driver/CUDA', gpu.driver_version + ' / ' + gpu.cuda_version],
    ['P-state', gpu.p_state],
    ['Graphics', gpu.graphics_clock_mhz + ' MHz'],
    ['Memory clock', gpu.memory_clock_mhz + ' MHz'],
    ['Fan', gpu.fan_speed + '%' + (wide ? ' / ' + gpu.fan_speed_rpm + ' RPM' : '')],
    ['Power limit', Math.round(gpu.power_limit) + ' W'],
    ['PCIe link', gpu.pcie_gen + ' ' + gpu.pcie_link_width]
  ];
  if (wide) {
    details.push(['PCIe RX / TX', (gpu.pcie_rx_kbps / 1024).toFixed(1) + ' / ' +
      (gpu.pcie_tx_kbps / 1024).toFixed(1) + ' MiB/s']);
    details.push(['ECC errors', String(gpu.ecc_errors)], ['Perf. cap', gpu.performance_cap]);
  }
  for (const [label, value] of details) {
    s.put(left, row, label, 'muted');
    s.right(right, row++, value);
  }

  drawJobs(s, 0, jobsY, s.w, jobsHeight, jobsFor(gpu),
    'MY PROCESSES  ' + GPU_REVIEW.user + '  /  GPU ' + gpu.gpu_id);
}

function drawFleet(s, gpu) {
  const wide = s.w >= 100;
  const devices = GPU_REVIEW.gpus;
  const matrixHeight = wide ? 17 : 16;
  const util = wide ? { x: 21, w: 23, end: 48 } : { x: 8, w: 14, end: 26 };
  const mem = wide ? { x: 52, w: 24, end: 80 } : { x: 29, w: 13, end: 46 };
  const gibEnd = wide ? 96 : 61;
  const wattEnd = wide ? 104 : 70;
  const tempEnd = wide ? 112 : 77;

  s.box(0, 1, s.w, matrixHeight, `GPU MATRIX   ${devices.length} devices   60s`);
  s.put(2, 2, wide ? 'GPU / device' : 'GPU', 'muted');
  s.put(util.x, 2, wide ? 'Utilization  0–100%' : 'Util  0–100%', 'cyan');
  s.put(mem.x, 2, 'VRAM  0–100%', 'gold');
  s.right(gibEnd, 2, 'Used/cap GiB', 'muted');
  s.right(wattEnd, 2, 'Power', 'muted');
  s.right(tempEnd, 2, 'Temp', 'muted');
  if (wide) s.right(117, 2, 'Mine', 'muted');

  devices.forEach((device, i) => {
    const y = 3 + i * 3;
    const active = device.gpu_id === gpu.gpu_id;
    const lead = active ? '>' : ' ';
    s.put(2, y, wide ? `${lead} GPU ${device.gpu_id}` : `${lead} ${device.gpu_id}`, active ? 'sel' : 'fg');
    s.put(wide ? 4 : 2, y + 1, wide ? device.short_name : device.p_state, 'muted');
    s.plot(util.x, y, util.w, 2, device.history.util, 100, 'cyan');
    s.right(util.end, y, `${device.utilization}%`, 'cyan');
    s.plot(mem.x, y, mem.w, 2, device.history.vram, device.memory_total, 'gold');
    s.right(mem.end, y, `${Math.round(100 * device.memory_used / device.memory_total)}%`, 'gold');
    s.right(gibEnd, y, `${fmtGiB(device.memory_used)}/${(device.memory_total / 1024).toFixed(0)}`, 'fg');
    s.right(wattEnd, y, `${Math.round(device.power_usage)}W`, 'pink');
    s.right(tempEnd, y, `${device.temperature}°C`, 'green');
    if (wide) s.right(117, y, String(device.current_user_process_count), 'fg');
  });

  [util, mem].forEach(axis => {
    s.put(axis.x, 14, '−60s', 'muted');
    s.right(axis.x + axis.w - 1, 14, 'now', 'muted');
  });
  const totalUsed = devices.reduce((n, d) => n + d.memory_used, 0);
  const totalCap = devices.reduce((n, d) => n + d.memory_total, 0);
  const totalWatts = devices.reduce((n, d) => n + d.power_usage, 0);
  s.put(2, matrixHeight - 1, `Total  ${fmtGiB(totalUsed)} / ${totalCap / 1024} GiB VRAM     ${Math.round(totalWatts)} W board power`, 'fg');

  const y = matrixHeight + 1;
  const height = s.h - 1 - y;
  const jobsWidth = wide ? 76 : s.w;
  const scope = `PROCESSES   ${GPU_REVIEW.user} on GPU ${gpu.gpu_id} · ${gpu.short_name}`;
  drawJobs(s, 0, y, jobsWidth, height, jobsFor(gpu), scope);
  if (!wide) return;

  const x = jobsWidth;
  const panelWidth = s.w - x;
  s.box(x, y, panelWidth, height, `GPU ${gpu.gpu_id}   POWER / TEMPERATURE   60s`);
  const plotWidth = panelWidth - 4;
  s.put(x + 2, y + 1, 'Board power', 'muted');
  s.right(s.w - 3, y + 1, `${Math.round(gpu.power_usage)} / ${gpu.power_limit} W`, 'pink');
  s.plot(x + 2, y + 2, plotWidth, 2, gpu.history.power, gpu.power_limit, 'pink');
  s.put(x + 2, y + 5, 'Temperature', 'muted');
  s.right(s.w - 3, y + 5, `${gpu.temperature}°C`, 'green');
  s.plot(x + 2, y + 6, plotWidth, 2, gpu.history.temp, 100, 'green');
  s.put(x + 2, y + 8, '−60s', 'muted');
  s.right(s.w - 3, y + 8, 'now', 'muted');
}

function drawWorkloads(s, gpu) {
  const devices = GPU_REVIEW.gpus;
  const jobs = devices.flatMap(jobsFor)
    .sort((a, b) => b.used_memory_mb - a.used_memory_mb || a.pid - b.pid);
  const wide = s.w >= 100;
  const tableWidth = wide ? 84 : s.w;
  const topHeight = jobs.length + 3;
  const jobsTitle = `MY PROCESSES · ${GPU_REVIEW.user} · all ${devices.length} GPUs · VRAM ↓`;
  drawJobs(s, 0, 1, tableWidth, topHeight, jobs, jobsTitle, gpu.gpu_id);

  if (wide) {
    const x = tableWidth;
    const w = s.w - x;
    s.box(x, 1, w, topHeight, `MY VRAM · ${GPU_REVIEW.user}`);
    s.put(x + 2, 2, 'GPU', 'muted');
    s.right(s.w - 3, 2, 'Allocated / capacity', 'muted');
    devices.forEach((device, index) => {
      const y = 3 + 2 * index;
      const mine = device.processes.reduce((sum, p) => sum + p.used_memory_mb, 0);
      const selected = device.gpu_id === gpu.gpu_id;
      s.put(x + 2, y, `${selected ? '›' : ' '} ${device.gpu_id}`, selected ? 'sel' : 'fg');
      s.right(s.w - 3, y, `${fmtGiB(mine)} / ${device.memory_total / 1024} GiB`, 'gold');
      s.bar(x + 2, y + 1, w - 4, mine, device.memory_total, 'gold');
    });
  }

  const historyY = topHeight + 1;
  const historyHeight = s.h - historyY - 1;
  const historyWidth = wide ? tableWidth : s.w;
  const title = `GPU ${gpu.gpu_id} · ${gpu.short_name} · −60s → now`;
  s.box(0, historyY, historyWidth, historyHeight, title, true);
  const chartHeight = Math.floor((historyHeight - 2) / 2);
  const colWidth = Math.floor((historyWidth - 2) / 2);
  const fields = [
    ['Utilization', `${gpu.utilization}%`, 'util', 100, 'cyan'],
    ['VRAM', `${fmtGiB(gpu.memory_used)} / ${gpu.memory_total / 1024} GiB`, 'vram', gpu.memory_total, 'gold'],
    ['Power', `${Math.round(gpu.power_usage)} / ${gpu.power_limit} W`, 'power', gpu.power_limit, 'pink'],
    ['Temperature', `${gpu.temperature}°C`, 'temp', 100, 'green'],
  ];
  fields.forEach(([label, reading, key, limit, color], i) => {
    const x = 2 + (i % 2) * colWidth;
    const y = historyY + 1 + Math.floor(i / 2) * chartHeight;
    const w = colWidth - 2;
    s.put(x, y, label);
    s.right(x + w - 1, y, reading, color);
    s.plot(x, y + 1, w, chartHeight - 1, gpu.history[key], limit, color);
  });
  if ((historyHeight - 2) % 2) {
    const y = s.h - 3;
    if (wide) {
      for (const x of [2, 2 + colWidth]) {
        s.put(x, y, '−60s', 'muted');
        s.right(x + colWidth - 3, y, 'now', 'muted');
      }
    } else {
      s.put(2, y, `P-state ${gpu.p_state}   Fan ${gpu.fan_speed}%   PCIe ${gpu.pcie_gen} ${gpu.pcie_link_width}`, 'muted');
    }
  }

  if (wide) {
    const x = tableWidth;
    s.box(x, historyY, s.w - x, historyHeight, `GPU ${gpu.gpu_id} · DEVICE`);
    const groups = [
      [['Power state', gpu.p_state], ['Fan', `${gpu.fan_speed}% · ${gpu.fan_speed_rpm} RPM`], ['ECC errors', gpu.ecc_errors]],
      [['Graphics clock', `${gpu.graphics_clock_mhz} MHz`], ['SM clock', `${gpu.sm_clock_mhz} MHz`], ['Memory clock', `${gpu.memory_clock_mhz} MHz`]],
      [['PCIe link', `${gpu.pcie_gen} ${gpu.pcie_link_width}`], ['PCIe RX / TX', `${gpu.pcie_rx_kbps} / ${gpu.pcie_tx_kbps} KB/s`]],
      [['Driver', gpu.driver_version], ['CUDA', gpu.cuda_version]],
    ];
    let y = historyY + 1;
    for (const group of groups) {
      group.forEach(([label, value]) => {
        s.put(x + 2, y, label, 'muted');
        s.right(s.w - 3, y, String(value));
        y++;
      });
      y++;
    }
  }
}
