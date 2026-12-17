// The WASI preview1 imports the extractor can reach: clock, randomness and stderr. It opens no files, so every
// other call answers ENOSYS.
const ESUCCESS = 0;
const EBADF = 8;
const ENOSYS = 52;

export class ExitError extends Error {}

export function wasiImports(getMemory, log = console.error) {
  const view = () => new DataView(getMemory().buffer);
  const bytes = (ptr, len) => new Uint8Array(getMemory().buffer, ptr, len);
  const decoder = new TextDecoder();
  const known = {
    args_sizes_get(countPtr, sizePtr) {
      view().setUint32(countPtr, 0, true);
      view().setUint32(sizePtr, 0, true);
      return ESUCCESS;
    },
    args_get: () => ESUCCESS,
    environ_sizes_get(countPtr, sizePtr) {
      view().setUint32(countPtr, 0, true);
      view().setUint32(sizePtr, 0, true);
      return ESUCCESS;
    },
    environ_get: () => ESUCCESS,
    clock_time_get(_id, _precision, timePtr) {
      view().setBigUint64(timePtr, BigInt(Date.now()) * 1000000n, true);
      return ESUCCESS;
    },
    random_get(ptr, len) {
      crypto.getRandomValues(bytes(ptr, len));
      return ESUCCESS;
    },
    fd_write(fd, iovsPtr, iovsLen, writtenPtr) {
      let written = 0;
      let text = "";
      for (let i = 0; i < iovsLen; i++) {
        const ptr = view().getUint32(iovsPtr + 8 * i, true);
        const len = view().getUint32(iovsPtr + 8 * i + 4, true);
        text += decoder.decode(bytes(ptr, len));
        written += len;
      }
      if (fd === 1 || fd === 2) log(text);
      view().setUint32(writtenPtr, written, true);
      return ESUCCESS;
    },
    fd_prestat_get: () => EBADF,
    fd_fdstat_get: () => EBADF,
    fd_close: () => EBADF,
    proc_exit(code) {
      throw new ExitError(`extractor exited with code ${code}`);
    },
  };
  return new Proxy(known, { get: (target, name) => target[name] ?? (() => ENOSYS) });
}
