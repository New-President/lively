// Installed before page scripts. Native mode instrumentation never creates work.
(() => {
    const fps = __FPS__, measure = __MEASURE__;
    const raf = window.requestAnimationFrame.bind(window);
    const cancel = window.cancelAnimationFrame.bind(window);
    let lastTimestamp = -1;
    if (measure) {
        window.__livelyBenchFrames = 0;
        window.__livelyBenchNativeRequests = 0;
    }
    function observed(timestamp) {
        if (measure && timestamp !== lastTimestamp) {
            lastTimestamp = timestamp;
            ++window.__livelyBenchFrames;
        }
    }
    function request(callback) {
        if (measure) ++window.__livelyBenchNativeRequests;
        return raf(callback);
    }
    if (!fps) {
        window.requestAnimationFrame = callback => {
            if (typeof callback !== 'function') throw new TypeError('callback must be callable');
            return request(timestamp => { observed(timestamp); callback(timestamp); });
        };
        return;
    }
    const period = 1000 / fps, pending = new Map();
    let sequence = 0, timer = null, native = null, delivering = false;
    let slot = Math.floor(performance.now() / period) + 1;
    function schedule() {
        if (delivering || timer !== null || native !== null || !pending.size) return;
        // Absolute slots: late frames skip missed slots instead of accumulating drift.
        slot = Math.max(slot, Math.floor(performance.now() / period) + 1);
        const wake = () => {
            const remaining = slot * period - performance.now();
            if (remaining > 0) { timer = setTimeout(wake, remaining); return; }
            timer = null;
            native = request(frame);
        };
        timer = setTimeout(wake, Math.max(0, slot * period - performance.now()));
    }
    function frame(timestamp) {
        native = null;
        observed(timestamp);
        slot = Math.max(slot + 1, Math.floor(timestamp / period) + 1);
        delivering = true;
        // Snapshot ids, retaining the map so cancellation inside a callback works.
        const ids = Array.from(pending.keys());
        for (const id of ids) {
            const callback = pending.get(id);
            if (!callback) continue;
            pending.delete(id);
            try { callback(timestamp); }
            catch (error) {
                if (typeof reportError === 'function') reportError(error);
                else setTimeout(() => { throw error; }, 0);
            }
        }
        delivering = false;
        schedule();
    }
    window.requestAnimationFrame = callback => {
        if (typeof callback !== 'function') throw new TypeError('callback must be callable');
        const id = ++sequence;
        pending.set(id, callback);
        schedule();
        return id;
    };
    window.cancelAnimationFrame = id => {
        pending.delete(Number(id));
        if (!pending.size && !delivering) {
            if (timer !== null) { clearTimeout(timer); timer = null; }
            if (native !== null) { cancel(native); native = null; }
        }
    };
})();
