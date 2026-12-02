import init, { compress_image, max_input_bytes } from "./pkg/stealth_web.js";

let ready;
self.onmessage = async ({data}) => {
  try {
    ready ??= init();
    await ready;
    if (data.bytes.byteLength > max_input_bytes()) throw new Error("Input exceeds engine limit");
    const options = data.options;
    const result = compress_image(new Uint8Array(data.bytes), options.target, options.format,
      options.quality, options.resize, options.alpha);
    try {
      const report = JSON.parse(result.report_json());
      const bytes = result.take_bytes();
      if (bytes.byteLength > options.target || report.output_bytes !== bytes.byteLength) {
        throw new Error("Engine violated output-size contract");
      }
      // Transfer an owned array, never the WebAssembly linear-memory buffer.
      const owned = bytes.slice().buffer;
      self.postMessage({id:data.id, ok:true, bytes:owned, report}, [owned]);
    } finally {
      result.free();
    }
  } catch (error) {
    self.postMessage({id:data.id, ok:false, error:String(error)});
  }
};
