package hxn;

import haxe.Exception;
import sys.thread.Mutex;
import sys.thread.Thread;

/**
	Delivers one native library's results to the app.

	The library has a single queue. It adds an entry for each watched future,
	stream or value that has something new: a settled future, a stream with
	an item, a changed value. This class drains that queue and calls the
	watchers registered for each entry. All results from a library are
	therefore delivered through one path, in order, and one wait covers all
	of them.

	A binding creates one for its library from two functions: `wait` takes a
	timeout in milliseconds (negative for no timeout) and returns whether
	anything is queued, and `next` returns the id of the next queued entry,
	or -1.

	`Future.then`, `Stream.listen` and `Reactive.follow` are built on `watch`.
	An app with its own reactive graph can call `follow` here directly.
**/
class Inbox {
	final wait:Int->Bool;
	final next:() -> Int;
	final lock = new Mutex();
	final watchers = new Map<Int, Array<() -> Bool>>();
	var watching = 0;
	// Ids watched since the last sync. Each gets an initial delivery regardless of what is queued.
	var due:Array<Int> = [];
	var driven = false;
	var looking = false;
	var sharedScheduled = false;
	var ownerPost:Null<(() -> Void)->Void>;
	#if !(emscripten || hxn_no_threads)
	var owner:Null<sys.thread.EventLoop>;
	// True from when the delivery thread posts a sync until it has run.
	var posted = false;

	// One thread waits for every library, so a program has one delivery
	// thread however many libraries it uses. It starts once and then sleeps
	// while nothing is watched, so it never needs to start again.
	static final deliveryLock = new Mutex();
	static final deliveryWake = new sys.thread.Lock();
	static final driving:Array<Inbox> = [];
	static var deliveryStarted = false;
	static var deliverySleeping = false;
	#end

	public function new(wait:Int->Bool, next:() -> Int) {
		this.wait = wait;
		this.next = next;
		Loop.inboxes.push(this);
	}

	/**
		Registers `deliver` to be called during `sync` whenever the library
		queues `id`, and once initially. `deliver` returns whether it should
		keep being called. Returns a function that unregisters it.
	**/
	public function watch(id:Int, deliver:() -> Bool):() -> Void {
		lock.acquire();
		var list = watchers.get(id);
		if (list == null)
			watchers.set(id, [deliver]);
		else
			list.push(deliver);
		watching++;
		due.push(id);
		lock.release();
		drive();
		return () -> unwatch(id, deliver);
	}

	/**
		Calls `sink` with a value the library keeps up to date, each time it
		has changed since `seen`, the version at which the caller read it.
		`wait` and `read` are the library's functions for that value, as
		described in `Reactive.follow`. Returns a function that stops it.
	**/
	public function follow<T>(id:Int, seen:Int, wait:(seen:Int, limit:Int) -> Int, read:() -> T, sink:T->Void):() -> Void {
		return watch(id, () -> {
			var version = wait(seen, 0);
			if (version == -1)
				return false;
			if (version != seen) {
				seen = version;
				sink(read());
			}
			return true;
		});
	}

	function unwatch(id:Int, deliver:() -> Bool):Void {
		lock.acquire();
		var list = watchers.get(id);
		if (list != null && list.remove(deliver)) {
			watching--;
			if (list.length == 0)
				watchers.remove(id);
		}
		lock.release();
	}

	// Static adapters can share an outbox. Preserve its notifications for
	// this inbox, then arrange delivery on the event thread that owns it.
	function enqueue(id:Int):Void {
		lock.acquire();
		if (!watchers.exists(id)) {
			lock.release();
			return;
		}
		if (due.indexOf(id) < 0)
			due.push(id);
		final post = !Loop.manual && !sharedScheduled ? ownerPost : null;
		if (post != null)
			sharedScheduled = true;
		lock.release();
		if (post != null)
			post(() -> {
				lock.acquire();
				sharedScheduled = false;
				lock.release();
				if (!Loop.manual)
					sync();
			});
	}

	/**
		Delivers this library's ready results on the calling thread. Returns
		whether anything is still being watched. `Loop.sync` calls this for
		every library.
	**/
	public function sync():Bool {
		lock.acquire();
		var first = due;
		due = [];
		lock.release();
		var failure:Null<Exception> = null;
		var look = (id:Int) -> {
			lock.acquire();
			var list = watchers.get(id);
			var called = list == null ? null : list.copy();
			lock.release();
			if (called != null)
				for (deliver in called) {
					var keep = false;
					// An exception from one watcher does not stop the others from being called.
					try {
						keep = deliver();
					} catch (error:Exception) {
						if (failure == null)
							failure = error;
					}
					if (!keep)
						unwatch(id, deliver);
				}
		};
		Reactive.batch(() -> {
			for (id in first)
				look(id);
			wait(0);
			var id = next();
			while (id >= 0) {
				for (inbox in Loop.inboxes.copy())
					if (inbox != this)
						inbox.enqueue(id);
				look(id);
				id = next();
			}
		});
		// The delivery may have dropped the last reference to a large native value.
		Gc.check();
		Log.flush();
		if (failure != null)
			throw failure;
		return watching > 0;
	}

	// Arranges for `sync` to be called while anything is watched, unless the app calls it itself.
	function drive():Void {
		if (Loop.manual)
			return;
		var events = Thread.current().events;
		#if (emscripten || hxn_no_threads)
		// No thread can block waiting on the library, so each turn polls it. Under Emscripten a
		// turn runs from the host's event loop, which then runs its own callbacks between turns.
		if (driven)
			return;
		driven = true;
		#if (cpp && emscripten)
		var post = hxn.native.Emscripten.later;
		#else
		var post = events.run;
		#end
		lock.acquire();
		ownerPost = post;
		lock.release();
		var turn:Null<() -> Void> = null;
		turn = () -> {
			if (Loop.manual) {
				driven = false;
				return;
			}
			var more = false;
			try {
				more = sync();
			} catch (error:Exception) {
				post(turn);
				throw error;
			}
			if (more)
				post(turn);
			else
				driven = false;
		};
		post(turn);
		#else
		// Schedules a sync so a new watcher's initial delivery does not wait for the library to queue something.
		if (!looking) {
			looking = true;
			events.run(() -> {
				looking = false;
				if (!Loop.manual)
					sync();
			});
		}
		if (driven)
			return;
		driven = true;
		lock.acquire();
		ownerPost = events.run;
		lock.release();
		owner = events;
		// Keeps the event loop alive while anything is watched.
		events.promise();
		deliveryLock.acquire();
		driving.push(this);
		final start = !deliveryStarted;
		deliveryStarted = true;
		final wake = deliverySleeping;
		deliverySleeping = false;
		deliveryLock.release();
		if (start)
			Thread.create(deliver);
		else if (wake)
			deliveryWake.release();
		#end
	}

	#if !(emscripten || hxn_no_threads)
	// Waits on each driven library in turn and posts its sync to the event
	// loop that owns it. A library is polled again only after the app has
	// handled its delivery, and the others are polled meanwhile. With one
	// library it waits on that library alone.
	static function deliver():Void {
		while (true) {
			deliveryLock.acquire();
			final done = [for (inbox in driving) if (!inbox.posted && (Loop.manual || inbox.watching == 0)) inbox];
			for (inbox in done)
				driving.remove(inbox);
			final waiting = [for (inbox in driving) if (!inbox.posted) inbox];
			final idle = driving.length == 0;
			if (idle)
				deliverySleeping = true;
			deliveryLock.release();
			for (inbox in done)
				inbox.retire();
			if (idle) {
				deliveryWake.wait();
				continue;
			}
			// Waits in short slices with a sleep between them, for runtimes
			// that run their other threads only while this one sleeps.
			final slice = Std.int(Math.max(1, 20 / Math.max(1, waiting.length)));
			final ready = [];
			for (inbox in waiting)
				if (inbox.wait(ready.length == 0 ? slice : 0))
					ready.push(inbox);
			if (ready.length == 0) {
				Sys.sleep(0.001);
				continue;
			}
			for (inbox in ready) {
				deliveryLock.acquire();
				inbox.posted = true;
				deliveryLock.release();
				final events = inbox.owner;
				events.promise();
				events.runPromised(() -> {
					var failure:Null<Exception> = null;
					if (!Loop.manual)
						try {
							inbox.sync();
						} catch (error:Exception) {
							failure = error;
						}
					deliveryLock.acquire();
					inbox.posted = false;
					deliveryLock.release();
					if (failure != null)
						throw failure;
				});
			}
		}
	}

	// Releases the event loop this inbox kept alive, and drives it again if
	// something was watched since the delivery thread let it go.
	function retire():Void {
		owner.runPromised(() -> {
			driven = false;
			if (watching > 0)
				drive();
		});
	}
	#end
}
