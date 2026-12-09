// Runs the X4 prepared-cache generator (tools/prepared_txt_real_vfnt compiled to WebAssembly)
// off the main thread. Message in: { text, latin, devanagari, gujarati?, options }.
// Message out: { ok: true, files: [[name, Uint8Array]], summary } or { ok: false, error }.

let wasm = null;

async function load() {
  if (wasm) return wasm;
  const res = await fetch("prepared_txt_wasm.wasm");
  if (!res.ok) throw new Error("Could not load the converter engine (prepared_txt_wasm.wasm).");
  const { instance } = await WebAssembly.instantiate(await res.arrayBuffer(), {});
  wasm = instance.exports;
  return wasm;
}

function put(w, bytes) {
  const ptr = w.vx_alloc(bytes.length);
  new Uint8Array(w.memory.buffer, ptr, bytes.length).set(bytes);
  return ptr;
}

self.onmessage = async (event) => {
  const { text, fonts, options } = event.data;
  try {
    const w = await load();
    const enc = new TextEncoder();
    const optText = Object.entries(options).map(([k, v]) => `${k}=${String(v).replace(/[\r\n]+/g, " ")}`).join("\n");
    // fonts blob: u8 font id, u32 length, bytes; repeated
    const total = fonts.reduce((n, [, b]) => n + 5 + b.byteLength, 0);
    const blob = new Uint8Array(total);
    let o = 0;
    for (const [id, buf] of fonts) {
      blob[o] = id;
      new DataView(blob.buffer).setUint32(o + 1, buf.byteLength, true);
      blob.set(new Uint8Array(buf), o + 5);
      o += 5 + buf.byteLength;
    }
    const inputs = [enc.encode(text), blob, enc.encode(optText)];
    const ptrs = inputs.map((b) => put(w, b));
    const status = w.vx_prepare(ptrs[0], inputs[0].length, ptrs[1], inputs[1].length, ptrs[2], inputs[2].length);
    ptrs.forEach((p, i) => w.vx_free(p, inputs[i].length));
    const out = new Uint8Array(w.memory.buffer, w.vx_result_ptr(), w.vx_result_len()).slice();
    w.vx_result_clear();
    if (status !== 0) {
      self.postMessage({ ok: false, error: new TextDecoder().decode(out) });
      return;
    }
    const view = new DataView(out.buffer);
    if (new TextDecoder().decode(out.subarray(0, 4)) !== "VXC1") throw new Error("Unexpected converter output.");
    const count = view.getUint32(4, true);
    let p = 8;
    const files = [];
    const dec = new TextDecoder();
    for (let i = 0; i < count; i++) {
      const nameLen = view.getUint16(p, true); p += 2;
      const name = dec.decode(out.subarray(p, p + nameLen)); p += nameLen;
      const len = view.getUint32(p, true); p += 4;
      files.push([name, out.slice(p, p + len)]); p += len;
    }
    const sLen = view.getUint32(p, true); p += 4;
    const summary = dec.decode(out.subarray(p, p + sLen));
    self.postMessage({ ok: true, files, summary }, files.map(([, d]) => d.buffer));
  } catch (err) {
    // A panic in the engine traps; reload it next time so memory starts clean.
    wasm = null;
    self.postMessage({ ok: false, error: String(err && err.message || err) });
  }
};
