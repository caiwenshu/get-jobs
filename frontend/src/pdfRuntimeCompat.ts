// PDF.js legacy supplies Promise.try, but still requires withResolvers (Safari 17.4+).
// Keep the fallback in both the PDF main module and its worker for macOS 13 WebKit.
export {}
type Capability<T> = { promise: Promise<T>; resolve: (value: T | PromiseLike<T>) => void; reject: (reason?: unknown) => void }
type CompatiblePromise = PromiseConstructor & { withResolvers?: <T>(this: PromiseConstructor) => Capability<T> }
const constructor = Promise as CompatiblePromise
if (!constructor.withResolvers) {
  Object.defineProperty(constructor, 'withResolvers', {
    configurable: true,
    writable: true,
    value: function <T>(this: PromiseConstructor): Capability<T> {
      let resolve!: Capability<T>['resolve'], reject!: Capability<T>['reject']
      const promise = new this<T>((onResolve, onReject) => { resolve = onResolve; reject = onReject })
      if (typeof resolve !== 'function' || typeof reject !== 'function') throw new TypeError('Invalid Promise constructor')
      return { promise, resolve, reject }
    },
  })
}
