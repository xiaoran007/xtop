// Work in terminal cells so a prototype cannot gain space from browser wrapping.
class ReviewScreen {
  constructor(width, height, blocks = false) {
    this.w = width;
    this.h = height;
    this.blocks = blocks;
    this.cells = Array.from({ length: height }, () =>
      Array.from({ length: width }, () => ({ char: ' ', color: 'fg' })));
  }

  put(x, y, text, color = 'fg') {
    if (y < 0 || y >= this.h) return;
    for (const char of String(text)) {
      if (x >= this.w) break;
      if (x >= 0) this.cells[y][x] = { char, color };
      x++;
    }
  }

  right(end, y, text, color = 'fg') {
    this.put(end - String(text).length + 1, y, text, color);
  }

  box(x, y, w, h, title, selected = false) {
    const edge = selected ? 'sel' : 'edge';
    this.put(x, y, '┌' + '─'.repeat(w - 2) + '┐', edge);
    this.put(x, y + h - 1, '└' + '─'.repeat(w - 2) + '┘', edge);
    for (let row = y + 1; row < y + h - 1; row++) {
      this.put(x, row, '│', edge);
      this.put(x + w - 1, row, '│', edge);
    }
    this.put(x + 1, y, (' ' + title + ' ').slice(0, w - 2), selected ? 'sel' : 'fg');
  }

  // Histories run from the oldest sample to now, on one fixed 60-second axis.
  valueAt(values, fraction) {
    const at = fraction * (values.length - 1);
    const left = Math.floor(at);
    const right = Math.min(left + 1, values.length - 1);
    return values[left] + (values[right] - values[left]) * (at - left);
  }

  spark(x, y, width, values, max, color) {
    const levels = '▁▂▃▄▅▆▇█';
    let line = '';
    for (let col = 0; col < width; col++) {
      const value = this.valueAt(values, col / Math.max(width - 1, 1));
      line += levels[Math.round(Math.max(0, Math.min(value / max, 1)) * 7)];
    }
    this.put(x, y, line, color);
  }

  bar(x, y, width, value, max, color) {
    const used = Math.round(Math.max(0, Math.min(value / max, 1)) * width);
    this.put(x, y, '━'.repeat(width), 'edge');
    this.put(x, y, '━'.repeat(used), color);
  }

  plot(x, y, width, height, values, max, color) {
    if (width < 1 || height < 1) return;
    const dots = [[1, 8], [2, 16], [4, 32], [64, 128]];
    const pixels = Array.from({ length: height }, () => Array(width).fill(0));
    const columns = this.blocks ? width : width * 2;
    const rows = this.blocks ? height * 8 : height * 4;
    let previous;
    for (let col = 0; col < columns; col++) {
      const value = this.valueAt(values, col / Math.max(columns - 1, 1));
      const row = Math.round((1 - Math.max(0, Math.min(value / max, 1))) * (rows - 1));
      if (this.blocks) {
        this.put(x + col, y + Math.floor(row / 8), '█▇▆▅▄▃▂▁'[row % 8], color);
        for (let j = Math.floor(row / 8) + 1; j < height; j++) this.put(x + col, y + j, '█', color);
      } else {
        const from = previous ?? row;
        for (let j = Math.min(row, from); j <= Math.max(row, from); j++) {
          pixels[Math.floor(j / 4)][Math.floor(col / 2)] |= dots[j % 4][col % 2];
        }
      }
      previous = row;
    }
    if (!this.blocks) {
      pixels.forEach((line, index) => this.put(x, y + index,
        line.map(bits => bits ? String.fromCharCode(0x2800 + bits) : ' ').join(''), color));
    }
  }

  render(pre) {
    const lines = document.createDocumentFragment();
    for (const row of this.cells) {
      const line = document.createElement('div');
      for (let x = 0; x < this.w;) {
        const start = x, color = row[x].color;
        let chars = '';
        while (x < this.w && row[x].color === color) chars += row[x++].char;
        const run = document.createElement('span');
        run.className = 'gpu-' + color;
        run.style.width = (x - start) + 'ch';
        run.textContent = chars;
        line.append(run);
      }
      lines.append(line);
    }
    pre.replaceChildren(lines);
  }
}

const fmtGiB = mib => (mib / 1024).toFixed(1);
const jobsFor = gpu => gpu.processes.map(process => ({ ...process, gpu_id: gpu.gpu_id }));

function drawJobs(s, x, y, w, h, rows, title, selectedId) {
  s.box(x, y, w, h, title);
  const left = x + 2, right = x + w - 3;
  const command = w >= 95 ? left + 31 : left + 16;
  s.put(left, y + 1, 'GPU   PID', 'muted');
  if (w >= 95) s.put(left + 15, y + 1, 'TYPE', 'muted');
  s.put(command, y + 1, 'COMMAND', 'muted');
  s.right(right, y + 1, 'VRAM', 'muted');
  for (const [i, job] of rows.slice(0, h - 3).entries()) {
    const row = y + i + 2, selected = job.gpu_id === selectedId;
    s.put(left, row, (selected ? '▸' : ' ') + job.gpu_id, selected ? 'sel' : 'fg');
    s.put(left + 6, row, job.pid);
    if (w >= 95) s.put(left + 15, row, job.process_type, 'muted');
    const max = right - command - 10;
    const cmd = job.command_summary;
    s.put(command, row, cmd.length > max ? cmd.slice(0, max - 1) + '…' : cmd);
    s.right(right, row, fmtGiB(job.used_memory_mb) + ' GiB', 'gold');
  }
}
