// Shared by the offline browser app and the self-contained Windows Wi-Fi link.
// Browser storage is independent of paired storage and the app-shell cache.
const temporaryFiles = (() => {
  async function acquire(name) {
    if (!navigator.locks) return;
    return new Promise((resolve, reject) => {
      navigator.locks.request(name, () => new Promise(release => resolve(release))).catch(reject);
    });
  }

  // Local file pages in Chromium cannot open the private file system. Keep
  // their chunks in IndexedDB and read back Blob references, never a file-sized
  // ArrayBuffer. Each transfer owns a unique database until close or abort.
  async function indexedDestination() {
    const prefix = "meldhop-incoming-";
    const id = Array.from(crypto.getRandomValues(new Uint8Array(18)), b => b.toString(16).padStart(2,"0")).join("");
    const name = prefix + id;
    const request = operation => new Promise((resolve, reject) => {
      operation.onsuccess = () => resolve(operation.result);
      operation.onerror = () => reject(operation.error);
    });
    // Clean up interrupted transfers without touching another tab's download.
    if (navigator.locks && indexedDB.databases) {
      for (const old of await indexedDB.databases()) {
        if (old.name?.startsWith(prefix) && /^[a-f0-9-]{36}$/.test(old.name.slice(prefix.length))) {
          await navigator.locks.request(old.name, {ifAvailable:true}, grant => {
            if (grant) indexedDB.deleteDatabase(old.name);
          });
        }
      }
    }
    const release = await acquire(name);
    let db;
    try {
      const opening = indexedDB.open(name, 1);
      opening.onupgradeneeded = () => opening.result.createObjectStore("chunks", {autoIncrement:true});
      db = await request(opening);
    } catch (error) { release?.(); throw error; }
    let closed = false;
    function close() {
      if (!closed) {
        closed = true;
        db.close();
        indexedDB.deleteDatabase(name);
        release?.();
      }
    }
    return {
      write(block) {
        return new Promise((resolve,reject) => {
          const tx = db.transaction("chunks","readwrite");
          tx.oncomplete = () => resolve();
          tx.onabort = () => reject(tx.error);
          tx.objectStore("chunks").add(block);
        });
      },
      abort:close,
      release:close,
      async commit() {
        try {
          const parts = [];
          await new Promise((resolve,reject) => {
            const tx = db.transaction("chunks");
            tx.onabort = () => reject(tx.error);
            tx.oncomplete = () => resolve();
            const cursor = tx.objectStore("chunks").openCursor();
            cursor.onsuccess = () => {
              const row = cursor.result;
              if (!row) return;
              parts.push(row.value);
              row.continue();
            };
          });
          // Firefox keeps these blobs backed by the object store. Closing
          // the handle is safe, deleting the database breaks later downloads.
          // Release the backing store when its last download link is removed.
          const blob = new Blob(parts, {type:"application/octet-stream"});
          db.close();
          return blob;
        } catch (error) { close(); throw error; }
      }
    };
  }

  return {acquire,indexedDestination};
})();
