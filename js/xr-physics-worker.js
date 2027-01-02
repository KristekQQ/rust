let solve;

self.onmessage = async ({data}) => {
    try {
        if (data.kind === 'init') {
            const bindings = await import(data.bindingsUrl);
            if (typeof bindings.rim_physics_solve !== 'function') {
                throw new Error('Tracked RIM physics solver is unavailable');
            }
            // Instantiate only the WASM exports. The renderer start() needs a canvas.
            const source = data.module ?? new Request(data.wasmUrl, {cache:'no-store'});
            await bindings.default({module_or_path:source});
            solve = bindings.rim_physics_solve;
            self.postMessage({kind:'ready'});
            return;
        }
        if (data.kind !== 'solve' || !solve || !(data.bytes instanceof Uint8Array)) {
            throw new Error('Invalid tracked RIM physics request');
        }
        const bytes = solve(data.bytes);
        self.postMessage({kind:'result', id:data.id, bytes}, [bytes.buffer]);
    } catch (error) {
        self.postMessage({kind:'error', error:error?.message ?? String(error)});
    }
};
