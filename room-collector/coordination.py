"""Throttle server traffic while local League observation continues independently."""
import json
import time


class Coordination:
    def __init__(self):
        self.queue = None
        self.payload = None
        self.next_sync = 0
        self.failures = 0
        self.error = None
        self.did_sync = False

    def sync(self, payload, send):
        now = time.monotonic()
        encoded = json.dumps(payload, sort_keys=True)
        self.did_sync = False
        changed = encoded != self.payload
        if now < self.next_sync and (self.error is not None or not changed):
            if self.error is not None:
                raise self.error
            return self.queue
        self.did_sync = True
        try:
            queue = send(payload)
        except Exception as error:
            self.failures += 1
            self.error = error
            self.next_sync = now + min(60, 5 * 2 ** min(self.failures - 1, 4))
            raise
        self.queue = queue
        self.payload = encoded
        self.error = None
        self.failures = 0
        self.next_sync = now + max(5, min(20, queue.get("heartbeatSeconds", 10)))
        return queue
