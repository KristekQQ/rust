export function parsePersonVideoPacket(buffer) {
    const header = new DataView(buffer);
    if (header.byteLength < 13) return null;
    const magic = header.getUint32(0);
    const start = magic === 0x4d435632 ? 16 : magic === 0x4d435631 ? 8 : 0;
    if (!start || header.byteLength < start + 5) return null;
    const captureAt = start === 16 ? header.getFloat64(8) : null;
    if (start === 16 && (!Number.isFinite(captureAt) || captureAt <= 0)) return null;
    const width = header.getUint16(4), height = header.getUint16(6);
    if (width < 32 || height < 32 || width > 1920 || height > 1920) return null;
    const data = new Uint8Array(buffer, start);
    let codec, idr = false, pps = false;
    for (let i = 0; i < data.length - 3; i++) {
        if (data[i] !== 0 || data[i + 1] !== 0 || data[i + 2] !== 1) continue;
        const nal = i + 3;
        const type = data[nal] & 31;
        if (type === 7 && nal + 3 < data.length) {
            const hex = byte => byte.toString(16).padStart(2, '0');
            codec = 'avc1.' + hex(data[nal + 1]) + hex(data[nal + 2]) + hex(data[nal + 3]);
        }
        if (type === 8) pps = true;
        if (type === 5) idr = true;
        // A non-IDR picture needs no more parsing once its first slice is found.
        if (type === 1 || (codec && pps && idr)) break;
    }
    return {width, height, data, codec, key: !!codec && pps && idr, captureAt};
}
