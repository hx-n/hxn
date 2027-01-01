use hxn_gen::{File, Library, Number, Receiver, Type, parse};

// The library's Haxe classes, the same for every runtime.
fn classes(library: &Library) -> Vec<File> {
    hxn_gen::haxe_classes(library)
}

const SOURCE: &str = r#"
/// A device that plays sound.
#[hxn::interface]
pub struct AudioDevice {
    handle: u64,
}

#[hxn::interface(weighed)]
pub struct Mixer;

struct NotExposed;

#[hxn::methods]
impl AudioDevice {
    pub fn new(path: &str, sample_rate: i32) -> Result<Self, OpenError> {
        todo!()
    }

    /// Queues samples.
    /// Returns how many were taken.
    pub fn write(&mut self, pcm: &[u8]) -> Result<i32, WriteError> {
        todo!()
    }

    pub fn is_open(&self) -> bool {
        true
    }

    #[hxn(blocking)]
    pub fn drain(&mut self) {}

    pub fn default_gain() -> f64 {
        1.0
    }

    pub fn name(&self) -> String {
        String::new()
    }

    pub fn route(&mut self, mixer: &mut Mixer, fallback: Option<&AudioDevice>) -> Option<Mixer> {
        None
    }

    pub fn duplicate(&self) -> Result<AudioDevice, OpenError> {
        todo!()
    }

    pub fn finish(self) -> i32 {
        0
    }

    pub fn play(&self, position: &AtomicI32, cancel: &AtomicFlag) {}

    pub fn level(&self) -> Arc<AtomicI32> {
        todo!()
    }

    pub fn muted(&self) -> Arc<AtomicFlag> {
        todo!()
    }

    fn internal(&self) {}
}

#[hxn::methods]
impl Mixer {
    pub fn attach(&self, device: &AudioDevice) {}
}

impl AudioDevice {
    pub fn not_exposed<T>(&self, value: T) {}
}
"#;

fn handle(interface: &str, nullable: bool) -> Type {
    Type::Handle {
        interface: interface.to_owned(),
        nullable,
    }
}

#[test]
fn reads_the_marked_items_and_nothing_else() {
    let library = parse("audio", SOURCE).unwrap();
    assert_eq!(library.name, "audio");
    let names: Vec<_> = library.interfaces.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, ["AudioDevice", "Mixer"]);
    let device = &library.interfaces[0];
    assert_eq!(device.docs, ["A device that plays sound."]);
    let names: Vec<_> = device.methods.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "new",
            "write",
            "is_open",
            "drain",
            "default_gain",
            "name",
            "route",
            "duplicate",
            "finish",
            "play",
            "level",
            "muted"
        ]
    );

    let new = &device.methods[0];
    assert!(new.constructor && new.fallible);
    assert_eq!(new.receiver, Receiver::None);
    assert_eq!(new.returns, handle("AudioDevice", false));
    let params: Vec<_> = new
        .params
        .iter()
        .map(|p| (p.name.as_str(), p.ty.clone()))
        .collect();
    assert_eq!(params, [("path", Type::Str), ("sample_rate", Type::I32)]);

    let write = &device.methods[1];
    assert_eq!(write.receiver, Receiver::Exclusive);
    assert_eq!(write.params[0].ty, Type::Bytes);
    assert_eq!((write.returns.clone(), write.fallible), (Type::I32, true));
    assert_eq!(
        write.docs,
        ["Queues samples.", "Returns how many were taken."]
    );

    assert_eq!(device.methods[2].receiver, Receiver::Shared);
    assert_eq!(device.methods[2].returns, Type::Bool);
    assert!(device.methods[3].blocking && !device.methods[2].blocking);
    assert_eq!(device.methods[3].returns, Type::Void);
    assert_eq!(device.methods[4].receiver, Receiver::None);
    assert!(!device.methods[4].constructor);
    assert_eq!(device.methods[5].returns, Type::Str);

    // Another interface as a borrowed parameter, a nullable parameter, and a
    // return value.
    let route = &device.methods[6];
    assert_eq!(route.params[0].ty, handle("Mixer", false));
    assert!(route.params[0].exclusive);
    assert_eq!(route.params[1].ty, handle("AudioDevice", true));
    assert!(!route.params[1].exclusive);
    assert_eq!(route.returns, handle("Mixer", true));

    let duplicate = &device.methods[7];
    assert_eq!(duplicate.returns, handle("AudioDevice", false));
    assert!(duplicate.fallible && !duplicate.constructor);
    assert_eq!(device.methods[8].receiver, Receiver::Owned);

    let attach = &library.interfaces[1].methods[0];
    assert_eq!(attach.params[0].ty, handle("AudioDevice", false));
}

fn refused(method: &str) -> (usize, String) {
    let source = format!(
        "#[hxn::interface]\npub struct Thing;\n\n#[hxn::methods]\nimpl Thing {{\n    {method}\n}}\n"
    );
    let error = parse("thing", &source).unwrap_err();
    (error.line, error.message)
}

#[test]
fn a_future_or_a_stream_may_carry_no_object() {
    let source = "#[hxn::interface]\npub struct Thing;\n\n#[hxn::methods]\nimpl Thing {\n    pub fn find(&self) -> Future<Option<Thing>> { todo!() }\n    pub fn each(&self) -> Stream<Option<Thing>> { todo!() }\n}\n";
    let library = parse("thing", source).unwrap();
    for method in &library.interfaces[0].methods {
        assert!(
            matches!(&method.returns, Type::Future(of) | Type::Stream(of) if **of == handle("Thing", true))
        );
    }
}

#[test]
fn futures_and_streams_carry_lists_of_owned_objects() {
    let source = r#"
#[hxn::interface]
pub struct Thing;
#[hxn::interface(shared)]
pub struct Band;
#[hxn::methods]
impl Thing {
    pub fn batch() -> Future<Vec<Thing>> { todo!() }
    pub async fn later() -> Vec<Thing> { todo!() }
    pub fn groups() -> Stream<Vec<Arc<Band>>> { todo!() }
}
"#;
    let library = parse("thing", source).unwrap();
    let methods = &library.interfaces[0].methods;
    let list = Type::List {
        interface: String::from("Thing"),
    };
    assert_eq!(methods[0].returns, Type::Future(Box::new(list.clone())));
    assert_eq!(methods[1].returns, Type::Future(Box::new(list)));
    assert_eq!(methods[0].returns_name(), "future<list<Thing>>");
    assert_eq!(methods[2].returns_name(), "stream<list<Band>>");
    let c = hxn_gen::c_adapter(&library, "thing_core");
    let hl = hxn_gen::hl_adapter(&library, "thing_core");
    for adapter in [&c, &hl] {
        assert!(adapter.contains("this.take::<Vec<Thing>>()?"));
        assert!(adapter.contains("this.next::<Vec<Arc<Band>>>()?"));
        assert!(adapter.contains("AnyStream::from(stream)"));
        // These element take calls are required even when no method returns
        // a stream of individual objects.
        assert!(adapter.contains("fn hxn_thing_stream_next_thing("));
        assert!(adapter.contains("fn hxn_thing_stream_next_band("));
    }
    assert!(hl.contains("PXhxn_handle__Xhxn_handle_"));
    assert!(
        hxn_gen::c_header(&library)
            .contains("hxn_thing_future_take_list_thing(hxn_handle *self, hxn_handle **out")
    );
    let files = classes(&library);
    let thing = &files
        .iter()
        .find(|file| file.path == "Thing.hx")
        .unwrap()
        .text;
    assert!(thing.contains("function batch():hxn.Future<Array<Thing>>"));
    assert!(thing.contains("function groups():hxn.Stream<Array<Band>>"));
    let future = &files
        .iter()
        .find(|file| file.path == "HxnThingFuture.hx")
        .unwrap()
        .text;
    assert!(future.contains("ofListThing"));
    assert!(future.contains("for (item in "));
    assert!(files.iter().any(|file| file.path == "HxnThingStream.hx"));
    for (ty, expected) in [
        ("Signal<Vec<Thing>>", "a signal carries"),
        (
            "Future<Vec<Band>>",
            "shared interface is listed in its `Arc`",
        ),
        ("Future<Vec<Arc<Thing>>>", "needs `Thing` marked"),
        ("Future<Vec<Option<Thing>>>", "a future carries"),
    ] {
        let error = parse("thing", &source.replace("Future<Vec<Thing>>", ty)).unwrap_err();
        assert!(error.message.contains(expected), "{ty}: {}", error.message);
    }
    // A user interface must not share a take name with a batch type.
    let collision = format!(
        "{source}\n#[hxn::interface]\npub struct ListThing;\n#[hxn::methods]\nimpl ListThing {{ pub fn one() -> Future<ListThing> {{ todo!() }} }}"
    );
    assert!(
        parse("thing", &collision)
            .unwrap_err()
            .message
            .contains("calls of one name")
    );
}

#[test]
fn an_interface_taken_by_value_is_moved_out_of_its_handle() {
    let source = "#[hxn::interface]\npub struct Thing;\n\n#[hxn::methods]\nimpl Thing {\n    pub fn eat(&self, value: Thing, maybe: Option<Thing>) {}\n}\n";
    let library = parse("thing", source).unwrap();
    let eat = &library.interfaces[0].methods[0];
    assert!(
        eat.params
            .iter()
            .all(|param| param.taken && !param.exclusive)
    );
    assert_eq!(eat.params[1].ty, handle("Thing", true));
    let adapter = hxn_gen::c_adapter(&library, "thing");
    assert!(
        adapter.contains(
            "let value = Handle::<Thing>::from_raw(value)?.take()?.ok_or(Fault::Closed)?;"
        )
    );
}

// The generated classes share Haxe's top-level package, so none takes the
// name of one of its types.
#[test]
fn no_class_shadows_a_haxe_type() {
    let cases = [
        (
            "math",
            "#[hxn::function]\npub fn twice(x: i32) -> i32 { x * 2 }\n",
        ),
        (
            "lib",
            "#[hxn::interface]\npub struct Map;\n\n#[hxn::methods]\nimpl Map {}\n",
        ),
        (
            "lib",
            "#[hxn::function(class = \"String\")]\npub fn twice(x: i32) -> i32 { x * 2 }\n",
        ),
        (
            "lib",
            "#[hxn::data]\npub struct Date {\n    pub day: i32,\n}\n",
        ),
    ];
    for (library, source) in cases {
        let error = parse(library, source).unwrap_err();
        assert!(
            error.message.contains("a type of Haxe's top-level package"),
            "{source}: {}",
            error.message
        );
    }
    // The class can be named instead.
    parse(
        "math",
        "#[hxn::function(class = \"Maths\")]\npub fn twice(x: i32) -> i32 { x * 2 }\n",
    )
    .unwrap();
}

#[test]
fn says_where_and_why_something_cannot_cross() {
    let cases = [
        ("pub fn each<T>(&self, value: T) {}", "generic"),
        ("pub async fn later(&self) {}", "async"),
        ("pub unsafe fn raw(&self) {}", "unsafe"),
        (
            "pub fn size(&self, value: u128) {}",
            "wider than 64 bits does not cross",
        ),
        (
            "pub fn stamp(&self) -> Result<i128, String> { todo!() }",
            "wider than 64 bits does not cross",
        ),
        ("pub fn later(&self) -> Future<u128> { todo!() }", "carries"),
        (
            "pub fn maybe(&self) -> Option<Unknown> { todo!() }",
            "a result is one of",
        ),
        (
            "pub fn text(&self, value: String) {}",
            "a parameter is one of",
        ),
        (
            "pub fn other(&self, value: &Unmarked) {}",
            "a parameter is one of",
        ),
        (
            "pub fn items(&self) -> Vec<Unknown> { todo!() }",
            "a result is one of",
        ),
        (
            "pub fn view(&self) -> &Thing { todo!() }",
            "a result cannot borrow",
        ),
        (
            "pub fn all(&self) -> Vec<Arc<Thing>> { todo!() }",
            "needs `Thing` marked `#[hxn::interface(shared)]`",
        ),
        (
            "pub fn keep(&self, cell: Arc<AtomicI32>) {}",
            "a cell is lent for the call",
        ),
        (
            "pub fn cell(&self) -> AtomicI32 { todo!() }",
            "returned as `Arc<AtomicI32>`",
        ),
        (
            "pub fn new(&self) -> Self { todo!() }",
            "`new` is the constructor",
        ),
        ("pub fn new() -> i32 { 0 }", "`new` is the constructor"),
        ("pub fn drop(&mut self) {}", "`drop` names the export"),
        ("pub fn take(&self, out: i32) {}", "a name the adapters use"),
        (
            "#[hxn(inline)]\n    pub fn noted(&self) {}",
            "unknown note `inline`",
        ),
        (
            "pub fn twice(&self) {}\n    pub fn twice(&mut self) {}",
            "exposed twice",
        ),
    ];
    for (method, expected) in cases {
        let (line, message) = refused(method);
        assert!(message.contains(expected), "{method}: {message}");
        assert!((6..=7).contains(&line), "{method}: line {line}");
    }
}

#[test]
fn refuses_what_is_marked_wrongly() {
    let unmarked = "pub struct Thing;\n\n#[hxn::methods]\nimpl Thing {}\n";
    let error = parse("thing", unmarked).unwrap_err();
    assert_eq!(error.line, 4);
    assert!(error.message.contains("not marked `#[hxn::interface]`"));

    let private = "#[hxn::interface]\nstruct Thing;\n";
    assert!(
        parse("thing", private)
            .unwrap_err()
            .message
            .contains("`pub`")
    );

    let broken = "pub struct {";
    assert!(parse("thing", broken).unwrap_err().line > 0);

    let noted = "#[hxn::interface(heavy)]\npub struct Thing;\n";
    let error = parse("thing", noted).unwrap_err();
    assert_eq!(error.line, 1);
    assert!(error.message.contains("unknown note `heavy`"));

    for taken in ["Atomic", "Memory"] {
        let source = format!("#[hxn::interface]\npub struct {taken};\n");
        let error = parse("thing", &source).unwrap_err();
        assert_eq!(error.line, 2);
        assert!(error.message.contains("a name the adapters use"));
    }
}

#[test]
fn names_follow_each_language() {
    let library = parse("audio", SOURCE).unwrap();
    let adapter = hxn_gen::hl_adapter(&library, "audio_core");
    assert!(adapter.contains(
        "pub unsafe extern \"C-unwind\" fn hxn_audio_audio_device_default_gain() -> f64"
    ));
    assert!(adapter.contains("define_prim!(hlp_audio_audio_device_write, hxn_audio_audio_device_write, \"PXhxn_handle_Bi_i\");"));
    // Ash links every wasm library into one program, so each primitive
    // carries its library's name.
    assert!(
        adapter
            .match_indices("define_prim!(")
            .all(|(at, _)| adapter[at..].starts_with("define_prim!(hlp_audio_"))
    );
    assert!(adapter.contains("hxn_hl::blocking(|| this.drain())"));
    assert!(adapter.contains("use audio_core::{AudioDevice, Mixer};"));

    let header = hxn_gen::c_header(&library);
    assert!(header.contains("hxn_status hxn_audio_audio_device_new(hxn_slice path, int32_t sample_rate, hxn_handle **out, hxn_buf *err);"));
    assert!(header.contains("void hxn_audio_release(hxn_handle *self);"));

    let glue = hxn_gen::cpp_glue(&library);
    assert!(glue.contains("namespace audio_glue {"));
    assert!(glue.contains("hxn::Blocking zone;"));

    let haxe = &classes(&library)[0];
    assert_eq!(haxe.path, "AudioDevice.hx");
    assert!(
        haxe.text
            .contains("public function new(path:String, sampleRate:Int)")
    );
    assert!(
        haxe.text
            .contains("public static function defaultGain():Float")
    );
    assert!(haxe.text.contains("public function isOpen():Bool"));
    assert!(haxe.text.contains("public function close():Void"));

    // hxcpp calls the glue through one extern class, which also tells the
    // build what to include and link.
    let cpp = classes(&library);
    let native = &cpp.last().unwrap();
    assert_eq!(native.path, "HxnAudioNative.hx");
    // Declared in Haxe types; hxn.Native implements it for each runtime.
    assert!(
        native
            .text
            .contains("@:build(hxn.Native.library(\"audio\"))")
    );
    assert!(native.text.contains("<lib name=\"${AUDIO_LIB}\"/>"));
    assert!(
        native.text.contains(
            "static function audio_device_write(self:hxn.Handle, pcm:haxe.io.Bytes):Int;"
        )
    );
    for file in &cpp {
        assert!(!file.text.contains("__cpp__"), "{}", file.path);
        for (at, _) in file.text.match_indices("HxnAudioNative.") {
            let called = file.text[at + "HxnAudioNative.".len()..]
                .split('(')
                .next()
                .unwrap();
            assert!(
                native.text.contains(&format!("static function {called}(")),
                "{called} in {}",
                file.path
            );
        }
    }
    // On hxcpp each declaration calls the glue's function of its name.
    let glue = hxn_gen::cpp_glue(&library);
    for (at, _) in native.text.match_indices("\tstatic function ") {
        let declared = native.text[at + "\tstatic function ".len()..]
            .split('(')
            .next()
            .unwrap();
        assert!(
            glue.contains(&format!(" {declared}(")) || glue.contains(&format!("*{declared}(")),
            "{declared}"
        );
    }
}

#[test]
fn objects_are_borrowed_going_in_and_owned_coming_out() {
    let library = parse("audio", SOURCE).unwrap();

    let c = hxn_gen::c_adapter(&library, "audio_core");
    assert!(c.contains("let mut mixer = Handle::<Mixer>::from_raw(mixer)?.borrow_mut()?;"));
    assert!(c.contains("let fallback = if fallback.is_null() { None } else { Some(Handle::<AudioDevice>::from_raw(fallback)?.borrow()?) };"));
    assert!(c.contains(
        "this.route(&mut mixer, fallback.as_deref()).map_or(std::ptr::null_mut(), Handle::into_raw)"
    ));
    assert!(c.contains("Ok(Handle::into_raw(this.duplicate()?))"));
    assert!(c.contains(
        "let this = Handle::<AudioDevice>::from_raw(this)?.take()?.ok_or(Fault::Closed)?;"
    ));

    let hl = hxn_gen::hl_adapter(&library, "audio_core");
    assert!(hl.contains("\"PXhxn_handle_Xhxn_handle_Xhxn_handle__Xhxn_handle_\""));
    assert!(hl.contains(
        "let this = hxn_hl::handle::<AudioDevice>(this)?.take()?.ok_or(Fault::Closed)?;"
    ));

    let header = hxn_gen::c_header(&library);
    assert!(header.contains("hxn_status hxn_audio_audio_device_route(hxn_handle *self, hxn_handle *mixer, hxn_handle *fallback, hxn_handle **out, hxn_buf *err);"));

    let device = &classes(&library)[0].text;
    assert!(
        device
            .contains("public function route(mixer:Mixer, fallback:Null<AudioDevice>):Null<Mixer>")
    );
    assert!(device.contains("mixer == null ? null : mixer.hxnRaw"));
    assert!(device.contains("return made == null ? null : Mixer.hxnAdopt(made);"));
    assert!(
        device.contains(
            "return AudioDevice.hxnAdopt(HxnAudioNative.audio_device_duplicate(hxnRaw));"
        )
    );
    assert!(device.contains("public function finish():Int"));

    let manifest = hxn_gen::manifest(&library);
    assert!(
        manifest
            .contains("{ \"name\": \"mixer\", \"type\": \"Mixer\", \"borrow\": \"exclusive\" }")
    );
    assert!(manifest.contains("\"returns\": \"Mixer?\""));
    assert!(manifest.contains("\"kind\": \"consuming\""));
}

#[test]
fn cells_are_lent_going_in_and_kept_by_the_library_coming_out() {
    let library = parse("audio", SOURCE).unwrap();
    let device = &library.interfaces[0];
    let play = device.methods.iter().find(|m| m.name == "play").unwrap();
    assert_eq!(play.params[0].ty, Type::AtomicInt);
    assert_eq!(play.params[1].ty, Type::AtomicBool);
    assert!(library.returns_cells());

    let c = hxn_gen::c_adapter(&library, "audio_core");
    assert!(c.contains("position: *mut i32, cancel: *mut i32"));
    assert!(c.contains("AtomicFlag::from_ptr(cancel)"));
    assert!(c.contains("Ok(Handle::into_raw(AtomicFlag::into_int(this.muted())))"));
    assert!(c.contains("pub unsafe extern \"C\" fn hxn_audio_atomic_cell(this: RawHandle, out: *mut *mut i32, err: *mut Buf) -> Status"));

    let hl = hxn_gen::hl_adapter(&library, "audio_core");
    assert!(hl.contains("\"PXhxn_handle_RiRi_v\""));
    assert!(hl.contains(
        "define_prim!(hlp_audio_atomic_cell, hxn_audio_atomic_cell, \"PXhxn_handle__Ri\");"
    ));

    let header = hxn_gen::c_header(&library);
    assert!(header.contains("hxn_status hxn_audio_audio_device_play(hxn_handle *self, int32_t *position, int32_t *cancel, hxn_buf *err);"));
    assert!(header.contains(
        "hxn_status hxn_audio_atomic_cell(hxn_handle *self, int32_t **out, hxn_buf *err);"
    ));

    let haxe = &classes(&library)[0].text;
    assert!(
        haxe.contains("public function play(position:hxn.AtomicInt, cancel:hxn.AtomicBool):Void")
    );
    assert!(haxe.contains("public function muted():hxn.AtomicBool"));
    // The native class gives the cell with its owner; a flag is made over it.
    assert!(haxe.contains("return HxnAudioNative.audio_device_level(hxnRaw);"));
    assert!(
        haxe.contains("return hxn.AtomicBool.over(HxnAudioNative.audio_device_muted(hxnRaw));")
    );
    let native = classes(&library).pop().unwrap().text;
    assert!(native.contains("static function audio_device_muted(self:hxn.Handle):hxn.AtomicInt;"));
    assert!(native.contains(
        "static function audio_device_play(self:hxn.Handle, position:hxn.AtomicInt, cancel:hxn.AtomicBool):Void;"
    ));

    let manifest = hxn_gen::manifest(&library);
    assert!(manifest.contains("{ \"name\": \"cancel\", \"type\": \"atomic_flag\" }"));
    assert!(manifest.contains("\"returns\": \"atomic_i32\""));
}

#[test]
fn what_a_library_holds_is_read_and_a_weighed_object_checks_it() {
    let library = parse("audio", SOURCE).unwrap();
    assert!(!library.interfaces[0].weighed && library.interfaces[1].weighed);

    // Every library has these exports, whatever it marked.
    let c = hxn_gen::c_adapter(&library, "audio_core");
    assert!(c.contains("pub extern \"C\" fn hxn_audio_memory_held() -> f64"));
    assert!(c.contains("pub extern \"C\" fn hxn_audio_memory_wanted() -> i32"));
    let hl = hxn_gen::hl_adapter(&library, "audio_core");
    assert!(hl.contains("define_prim!(hlp_audio_memory_held, hxn_audio_memory_held, \"P_d\");"));
    assert!(
        hl.contains("define_prim!(hlp_audio_memory_wanted, hxn_audio_memory_wanted, \"P_b\");")
    );
    let header = hxn_gen::c_header(&library);
    assert!(header.contains("double hxn_audio_memory_held(void);"));
    assert!(header.contains("int32_t hxn_audio_memory_wanted(void);"));

    let files = classes(&library);
    let memory = files
        .iter()
        .find(|file| file.path == "HxnAudioMemory.hx")
        .unwrap();
    assert!(
        memory
            .text
            .contains("public static final meter = new hxn.Gc.Meter(")
    );
    // Each class references the memory meter; only a weighed one checks
    // it.
    let (device, mixer) = (&files[0].text, &files[1].text);
    assert!(device.contains("static final hxnMemory = HxnAudioMemory.meter;"));
    assert!(!device.contains("hxnMemory.check();"));
    assert!(mixer.contains("static final hxnMemory = HxnAudioMemory.meter;"));
    assert!(mixer.contains("hxnMemory.check();"));

    // Where a value the library returned is given its owner, on each runtime.
    let mixer = &classes(&library)[1].text;
    assert!(mixer.contains("made.hxnRaw = hxnRaw;\n\t\thxnMemory.check();\n\t\treturn made;"));
    // And each of its methods checks first, since an earlier call may have
    // grown what it holds.
    let mixer = &classes(&library)[1].text;
    let attach = &mixer[mixer.find("public function attach(").unwrap()..];
    assert!(
        attach
            .trim_start_matches(|c| c != '{')
            .starts_with("{\n\t\thxnMemory.check();"),
        "{attach}"
    );

    let manifest = hxn_gen::manifest(&library);
    assert_eq!(manifest.matches("\"weighed\": true").count(), 1);
}

const SHARED: &str = r#"
#[hxn::interface(shared, weighed)]
pub struct Bus;

#[hxn::interface]
pub struct Tap {
    bus: Arc<Bus>,
}

#[hxn::methods]
impl Bus {
    pub fn new() -> Self {
        Bus
    }

    pub fn open() -> Arc<Bus> {
        todo!()
    }

    pub fn find(&self, name: &str) -> Option<Arc<Bus>> {
        None
    }
}

#[hxn::methods]
impl Tap {
    pub fn new(bus: Arc<Bus>) -> Self {
        todo!()
    }

    pub fn reads(&self, bus: &Bus) -> bool {
        false
    }

    pub fn rewire(&mut self, bus: Option<Arc<Bus>>, old: Option<&Bus>) -> Option<Bus> {
        None
    }
}
"#;

#[test]
fn a_shared_value_is_held_through_an_arc() {
    let library = parse("audio", SHARED).unwrap();
    let (bus, tap) = (&library.interfaces[0], &library.interfaces[1]);
    assert!(bus.shared && bus.weighed && !tap.shared);
    assert!(library.is_shared("Bus") && !library.is_shared("Tap"));
    assert!(!bus.methods[0].returns_arc && bus.methods[1].returns_arc);
    assert_eq!(bus.methods[2].returns, handle("Bus", true));
    assert!(tap.methods[0].params[0].kept && !tap.methods[1].params[0].kept);

    // The adapter wraps a value in an `Arc` unless it is returned in one, and
    // a parameter is the value or an `Arc` clone, as the function declares.
    let c = hxn_gen::c_adapter(&library, "audio_core");
    assert!(c.contains("Ok(Handle::into_raw(Arc::new(Bus::new())))"));
    assert!(c.contains("Ok(Handle::into_raw(Bus::open()))"));
    assert!(c.contains("let this = Handle::<Arc<Bus>>::from_raw(this)?.borrow()?;"));
    assert!(
        c.contains("Ok(this.find(name.as_str()?).map_or(std::ptr::null_mut(), Handle::into_raw))")
    );
    assert!(c.contains("Tap::new(Arc::clone(&bus))"));
    assert!(c.contains("Ok(i32::from(this.reads(&bus)))"));
    assert!(c.contains(
        "this.rewire(bus.as_deref().cloned(), old.as_deref().map(Arc::as_ref)).map(Arc::new).map_or(std::ptr::null_mut(), Handle::into_raw)"
    ));
    assert!(c.contains("Handle::<Arc<Bus>>::from_raw(this)?.take()?;"));
    assert!(c.contains("Ok(i32::from(Arc::ptr_eq(&this, &other)))"));
    assert!(c.contains("Ok(Handle::into_raw(Arc::downgrade(&this)))"));
    assert!(c.contains("let this = Handle::<Weak<Bus>>::from_raw(this)?.borrow()?;"));
    assert!(c.contains("pub unsafe extern \"C\" fn hxn_audio_bus_weak_close("));

    let hl = hxn_gen::hl_adapter(&library, "audio_core");
    assert!(hl.contains("Ok(hxn_hl::manage(Arc::new(Bus::new())))"));
    assert!(hl.contains(
        "define_prim!(hlp_audio_bus_same, hxn_audio_bus_same, \"PXhxn_handle_Xhxn_handle__b\");"
    ));
    assert!(hl.contains(
        "define_prim!(hlp_audio_bus_weak, hxn_audio_bus_weak, \"PXhxn_handle__Xhxn_handle_\");"
    ));
    assert!(hl.contains(
        "define_prim!(hlp_audio_bus_weak_upgrade, hxn_audio_bus_weak_upgrade, \"PXhxn_handle__Xhxn_handle_\");"
    ));
    assert!(hl.contains(
        "define_prim!(hlp_audio_bus_weak_close, hxn_audio_bus_weak_close, \"PXhxn_handle__v\");"
    ));

    let header = hxn_gen::c_header(&library);
    assert!(header.contains(
        "hxn_status hxn_audio_bus_same(hxn_handle *self, hxn_handle *other, int32_t *out, hxn_buf *err);"
    ));
    assert!(header.contains(
        "hxn_status hxn_audio_bus_weak_upgrade(hxn_handle *self, hxn_handle **out, hxn_buf *err);"
    ));
    let glue = hxn_gen::cpp_glue(&library);
    assert!(glue.contains("inline bool bus_same(void *self, void *other)"));
    assert!(glue.contains("inline void *bus_weak_upgrade(void *self)"));

    let files = classes(&library);
    let paths: Vec<_> = files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "Bus.hx",
            "Tap.hx",
            "BusWeak.hx",
            "HxnAudioMemory.hx",
            "HxnAudioNative.hx"
        ]
    );
    let (bus, tap, weak) = (&files[0].text, &files[1].text, &files[2].text);
    assert!(bus.contains("public function same(other:Null<Bus>):Bool"));
    assert!(bus.contains("public function weak():BusWeak"));
    assert!(bus.contains("Gives up this object's share"));
    assert!(!tap.contains("function same(") && !tap.contains("function weak("));
    assert!(weak.contains("public function upgrade():Null<Bus>"));
    assert!(weak.contains("public function close():Void"));

    let manifest = hxn_gen::manifest(&library);
    assert_eq!(manifest.matches("\"shared\": true").count(), 1);
}

#[test]
fn a_shared_value_is_never_borrowed_exclusively() {
    let cases = [
        (
            "pub fn set(&mut self) {}",
            "reached from more than one place",
        ),
        ("pub fn end(self) {}", "reached from more than one place"),
        (
            "pub fn other(&self, thing: &mut Thing) {}",
            "reached from more than one place",
        ),
        ("pub fn same(&self) {}", "has a `same` of hxn's"),
        ("pub fn weak(&self) {}", "has a `weak` of hxn's"),
        (
            "pub fn take(&self, thing: &Arc<Thing>) {}",
            "or `Arc<T>` to keep a share",
        ),
        (
            "pub fn keep(&self, plain: Arc<Plain>) {}",
            "needs `Plain` marked `#[hxn::interface(shared)]`",
        ),
        (
            "pub fn give(&self) -> Arc<Plain> { todo!() }",
            "needs `Plain` marked `#[hxn::interface(shared)]`",
        ),
        (
            "pub fn boxed(self: Box<Self>) {}",
            "a receiver is `&self`, `&mut self` or `self`",
        ),
    ];
    for (method, expected) in cases {
        let source = format!(
            "#[hxn::interface(shared)]\npub struct Thing;\n\n#[hxn::interface]\npub struct Plain;\n\n#[hxn::methods]\nimpl Thing {{\n    {method}\n}}\n"
        );
        let error = parse("thing", &source).unwrap_err();
        assert!(
            error.message.contains(expected),
            "{method}: {}",
            error.message
        );
        assert_eq!(error.line, 9, "{method}");
    }

    let clash = "#[hxn::interface(shared)]\npub struct Thing;\n\n#[hxn::interface]\npub struct ThingWeak;\n";
    let error = parse("thing", clash).unwrap_err();
    assert_eq!(error.line, 5);
    assert!(error.message.contains("is the weak reference to `Thing`"));
}

#[test]
fn bytes_come_back_with_their_length() {
    let source = "#[hxn::interface]\npub struct Disk;\n\n#[hxn::methods]\nimpl Disk {\n    pub fn read(&self, sector: i32) -> Result<Vec<u8>, String> { todo!() }\n}\n";
    let library = parse("store", source).unwrap();
    assert_eq!(library.interfaces[0].methods[0].returns, Type::Bytes);

    let c = hxn_gen::c_adapter(&library, "store_core");
    assert!(c.contains("out: *mut Buf, err: *mut Buf"));
    assert!(c.contains("Ok(Buf::from(this.read(sector)?))"));
    let glue = hxn_gen::cpp_glue(&library);
    assert!(glue.contains("inline Array<unsigned char> disk_read(void *self, int sector)"));
    assert!(glue.contains("return hxn::take_bytes(out);"));

    // HashLink's bytes do not carry a length, so it is written to a separate
    // parameter.
    let hl = hxn_gen::hl_adapter(&library, "store_core");
    assert!(hl.contains("this: *mut Managed, sector: i32, out: *mut i32) -> *mut vbyte"));
    assert!(hl.contains("\"PXhxn_handle_iRi_B\""));
    assert!(hl.contains("*out = i32::try_from(data.len()).map_err(|_| Fault::TooLarge)?;"));

    let haxe = &classes(&library)[0].text;
    assert!(haxe.contains("public function read(sector:Int):haxe.io.Bytes"));
    assert!(haxe.contains("return HxnStoreNative.disk_read(hxnRaw, sector);"));
    let native = classes(&library).pop().unwrap().text;
    assert!(
        native.contains("static function disk_read(self:hxn.Handle, sector:Int):haxe.io.Bytes;")
    );
    assert!(hxn_gen::manifest(&library).contains("\"returns\": \"bytes\""));
}

const LATER: &str = r#"
#[hxn::interface]
pub struct Radio;

#[hxn::interface(shared)]
pub struct Band;

#[hxn::methods]
impl Radio {
    pub fn tune(&self, station: &str) -> Future<i32> {
        todo!()
    }

    pub fn open(path: &str) -> Result<Future<Radio>, String> {
        todo!()
    }

    pub fn band(&self) -> Future<Arc<Band>> {
        todo!()
    }

    pub fn titles(&self) -> Stream<String> {
        todo!()
    }

    pub fn level(&self) -> Signal<f64> {
        todo!()
    }

    pub fn peak(&self) -> Signal<f64> {
        todo!()
    }
}
"#;

#[test]
fn results_over_time_are_handles_the_library_answers_for() {
    let library = parse("fm", LATER).unwrap();
    assert!(library.returns_later());
    let methods = &library.interfaces[0].methods;
    assert_eq!(methods[0].returns, Type::Future(Box::new(Type::I32)));
    assert_eq!(
        methods[1].returns,
        Type::Future(Box::new(handle("Radio", false)))
    );
    assert!(methods[1].fallible);
    assert_eq!(methods[3].returns, Type::Stream(Box::new(Type::Str)));
    assert_eq!(methods[4].returns, Type::Signal(Box::new(Type::F64)));

    // Returned type-erased, and taken by carried type. One export serves
    // every function that returns the same type.
    let c = hxn_gen::c_adapter(&library, "fm_core");
    assert!(c.contains("use hxn_future::{AnyFuture, AnySignal, AnyStream, outbox};"));
    assert!(c.contains("Ok(Handle::into_raw(AnyFuture::from(this.tune(station.as_str()?))))"));
    assert!(c.contains("Ok(Handle::into_raw(AnyFuture::from(Radio::open(path.as_str()?)?)))"));
    assert!(c.contains("pub extern \"C\" fn hxn_fm_outbox_next() -> i32"));
    assert!(c.contains("pub unsafe extern \"C\" fn hxn_fm_future_wait(this: RawHandle, milliseconds: i32, out: *mut i32, err: *mut Buf) -> Status"));
    assert!(c.contains("this.take::<i32>()"));
    assert!(c.contains("Ok(Handle::into_raw(this.take::<Radio>()?))"));
    assert!(c.contains("Ok(Handle::into_raw(this.take::<Arc<Band>>()?))"));
    assert!(c.contains("Ok(Buf::from(this.next::<String>()?))"));
    assert!(c.contains("pub unsafe extern \"C\" fn hxn_fm_signal_wait(this: RawHandle, seen: i32, milliseconds: i32, out: *mut i32, err: *mut Buf) -> Status"));
    assert_eq!(c.matches("fn hxn_fm_signal_get_float(").count(), 1);

    let hl = hxn_gen::hl_adapter(&library, "fm_core");
    assert!(hl.contains("Ok(hxn_hl::manage(AnyStream::from(this.titles())))"));
    assert!(hl.contains("\"PXhxn_handle_OBi__Xhxn_handle_\""));
    assert!(hl.contains("define_prim!(hlp_fm_outbox_wait, hxn_fm_outbox_wait, \"Pi_b\");"));
    assert!(
        hl.contains("define_prim!(hlp_fm_future_wait, hxn_fm_future_wait, \"PXhxn_handle_i_i\");")
    );
    assert!(hl.contains("Ok(hxn_hl::blocking(|| this.wait_millis(milliseconds)) as i32)"));
    assert!(
        hl.contains("define_prim!(hlp_fm_signal_wait, hxn_fm_signal_wait, \"PXhxn_handle_ii_i\");")
    );
    assert!(hl.contains(
        "define_prim!(hlp_fm_future_take_radio, hxn_fm_future_take_radio, \"PXhxn_handle__Xhxn_handle_\");"
    ));
    assert!(hl.contains(
        "define_prim!(hlp_fm_stream_next_text, hxn_fm_stream_next_text, \"PXhxn_handle__B\");"
    ));

    let header = hxn_gen::c_header(&library);
    assert!(header.contains("int32_t hxn_fm_outbox_wait(int32_t milliseconds);"));
    assert!(header.contains("hxn_status hxn_fm_signal_wait(hxn_handle *self, int32_t seen, int32_t milliseconds, int32_t *out, hxn_buf *err);"));
    assert!(header.contains(
        "hxn_status hxn_fm_future_take_band(hxn_handle *self, hxn_handle **out, hxn_buf *err);"
    ));
    let glue = hxn_gen::cpp_glue(&library);
    assert!(glue.contains("inline int signal_wait(void *self, int seen, int milliseconds)"));
    assert!(glue.contains("inline ::String stream_next_text(void *self)"));

    let files = classes(&library);
    let paths: Vec<_> = files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "Radio.hx",
            "Band.hx",
            "BandWeak.hx",
            "HxnFmFuture.hx",
            "HxnFmStream.hx",
            "HxnFmSignal.hx",
            "HxnFmInbox.hx",
            "HxnFmMemory.hx",
            "HxnFmNative.hx"
        ]
    );
    let radio = &files[0].text;
    assert!(radio.contains("public function tune(station:String):hxn.Future<Int>"));
    assert!(radio.contains("public static function open(path:String):hxn.Future<Radio>"));
    assert!(radio.contains("public function titles():hxn.Stream<String>"));
    assert!(radio.contains("public function level():hxn.Signal<Float>"));
    let future = &files[3].text;
    for maker in ["ofInt", "ofRadio", "ofBand"] {
        assert!(future.contains(&format!("function {maker}(")), "{maker}");
    }
    assert!(future.contains("new hxn.Future(HxnFmInbox.inbox, "));
    assert!(
        files[5]
            .text
            .contains("hxn.Reactive.follow(HxnFmInbox.inbox, ")
    );
    assert!(
        files[6]
            .text
            .contains("public static final inbox = new hxn.Inbox(")
    );
    let radio = &classes(&library)[0].text;
    assert!(radio.contains("return HxnFmFuture.ofInt(HxnFmNative.radio_tune(hxnRaw, station));"));
    assert!(radio.contains("return HxnFmStream.ofText(HxnFmNative.radio_titles(hxnRaw));"));

    let manifest = hxn_gen::manifest(&library);
    assert!(manifest.contains("\"returns\": \"future<Radio>\""));
    assert!(manifest.contains("\"returns\": \"signal<f64>\""));

    // A library that uses none of these does not reference `hxn-future`.
    let plain = parse("audio", SOURCE).unwrap();
    assert!(!plain.returns_later());
    assert!(!hxn_gen::c_adapter(&plain, "audio_core").contains("hxn_future"));
    assert!(!hxn_gen::hl_adapter(&plain, "audio_core").contains("outbox"));
}

#[test]
fn says_what_a_result_over_time_cannot_carry() {
    let cases = [
        (
            "pub fn done(&self) -> Future<Vec<Unknown>> { todo!() }",
            "a future carries one of",
        ),
        (
            "pub fn nothing(&self) -> Signal<()> { todo!() }",
            "a signal carries one of",
        ),
        (
            "pub fn all(&self) -> Stream<Vec<Option<Thing>>> { todo!() }",
            "a stream carries one of",
        ),
        (
            "pub fn now(&self) -> Signal<Thing> { todo!() }",
            "a signal carries one of",
        ),
        (
            "pub fn other(&self) -> Future<Band> { todo!() }",
            "carried in its `Arc`: `Future<Arc<Band>>`",
        ),
        (
            "pub fn boxed(&self) -> Stream<Arc<Thing>> { todo!() }",
            "needs `Thing` marked `#[hxn::interface(shared)]`",
        ),
        (
            "pub fn take(&self, later: Future<i32>) {}",
            "a parameter is one of",
        ),
    ];
    for (method, expected) in cases {
        let source = format!(
            "#[hxn::interface]\npub struct Thing;\n\n#[hxn::interface(shared)]\npub struct Band;\n\n#[hxn::methods]\nimpl Thing {{\n    {method}\n}}\n"
        );
        let error = parse("thing", &source).unwrap_err();
        assert!(
            error.message.contains(expected),
            "{method}: {}",
            error.message
        );
        assert_eq!(error.line, 9, "{method}");
    }
    for taken in ["Future", "Stream", "Signal", "Outbox"] {
        let source = format!("#[hxn::interface]\npub struct {taken};\n");
        assert!(
            parse("thing", &source)
                .unwrap_err()
                .message
                .contains("a name the adapters use")
        );
    }
}

#[test]
fn a_function_is_lent_for_the_call_and_can_fail() {
    let source = r#"
#[hxn::interface]
pub struct Mesh;

#[hxn::methods]
impl Mesh {
    pub fn each<E>(&mut self, scale: f64, mut f: impl FnMut(i32, f64) -> Result<bool, E>) -> Result<i32, E> {
        todo!()
    }

    pub fn tick<E>(f: impl Fn() -> Result<(), E>) -> Result<(), E> {
        f()
    }

    pub fn again<E>(&self, g: impl Fn() -> Result<(), E>) -> Result<(), E> {
        g()
    }
}
"#;
    let library = parse("geo", source).unwrap();
    let each = &library.interfaces[0].methods[0];
    assert_eq!(
        each.params[1].ty,
        Type::Lent {
            params: vec![Type::I32, Type::F64],
            returns: Box::new(Type::Bool),
        }
    );
    assert!(each.fallible);

    // One function pointer type and one trampoline per callback shape,
    // however many functions accept it.
    let c = hxn_gen::c_adapter(&library, "geo_core");
    assert_eq!(c.matches("type LentIDToB = ").count(), 1);
    assert_eq!(c.matches("type LentToV = ").count(), 1);
    assert!(c.contains(
        "type LentIDToB = unsafe extern \"C\" fn(*mut c_void, i32, f64, *mut i32) -> Status;"
    ));
    assert!(c.contains("scale: f64, f: Callback<LentIDToB>, out: *mut i32"));
    assert!(c.contains("this.each(scale, |a0, a1| f.invoke(a0, a1).map(|out| out != 0))?"));
    assert!(c.contains("Mesh::tick(|| f.invoke().map(|_| ()))?"));

    let hl = hxn_gen::hl_adapter(&library, "geo_core");
    assert!(hl.contains("\"PXhxn_handle_dPid_Nb_i\""));
    assert!(hl.contains("\"PP_b_v\""));
    assert!(hl.contains("let f = Callback::from_raw(lent_id_to_b as LentIDToB, f.cast(), None);"));
    assert!(hl.contains("unsafe extern \"C\" fn lent_id_to_b(env: *mut c_void, a0: i32, a1: f64, out: *mut i32) -> Status"));
    assert!(hl.contains(
        "let mut args: [*mut vdynamic; 2] = [hxn_hl::box_i32(a0), hxn_hl::box_f64(a1)];"
    ));
    assert_eq!(hl.matches("fn lent_to_v(").count(), 1);

    let header = hxn_gen::c_header(&library);
    assert!(header.contains("hxn_status hxn_geo_mesh_each(hxn_handle *self, double scale, hxn_callback f, int32_t *out, hxn_buf *err);"));
    let glue = hxn_gen::cpp_glue(&library);
    assert!(
        glue.contains("inline hxn_status lent_id_to_b(void *env, int a0, double a1, int *out)")
    );
    assert!(glue.contains("inline int mesh_each(void *self, double scale, Dynamic f)"));
    assert!(glue.contains("hxn_callback f_lent = { (void *)lent_id_to_b, f.mPtr, 0 };"));

    // The Haxe method wraps the callback it was passed and makes the call
    // inside `during`.
    let files = classes(&library);
    let mesh = &files[0].text;
    assert!(mesh.contains("public function each(scale:Float, f:(Int, Float) -> Bool):Int {"));
    assert!(mesh.contains("var fGuarded = function(a0:Int, a1:Float):Null<Bool> {"));
    assert!(mesh.contains("hxn.Callback.failed(error);"));
    assert!(mesh.contains("return hxn.Callback.during(() -> {"));
    assert!(mesh.contains("public static function tick(f:() -> Void):Void {"));
    assert!(mesh.contains("var fGuarded = function():Bool {"));
    assert!(mesh.contains("\t\t\treturn true;\n\t\t});"));
    let native = classes(&library).pop().unwrap().text;
    assert!(native.contains(
        "static function mesh_each(self:hxn.Handle, scale:Float, f:(Int, Float) -> Null<Bool>):Int;"
    ));
    assert!(hxn_gen::manifest(&library).contains("\"type\": \"fn(i32, f64) -> bool\""));
}

#[test]
fn a_lent_function_preserves_64_bit_integers() {
    let library = parse(
        "wide",
        r#"
#[hxn::interface]
pub struct Numbers;

#[hxn::methods]
impl Numbers {
    pub fn map<E>(value: i64, f: impl Fn(i64) -> Result<i64, E>) -> Result<i64, E> { todo!() }
    pub fn describe<E>(value: i64, f: impl Fn(&str, i64) -> Result<String, E>) -> Result<String, E> { todo!() }
    pub fn mixed<E>(f: impl Fn(bool, i64, f64, i32) -> Result<i64, E>) -> Result<i64, E> { todo!() }
}
"#,
    )
    .unwrap();
    assert_eq!(
        library.interfaces[0].methods[0].params[1].ty,
        Type::Lent {
            params: vec![Type::Data(hxn_gen::Data::I64)],
            returns: Box::new(Type::Data(hxn_gen::Data::I64)),
        }
    );
    // A full-width integer uses the data wire format inside a callback,
    // keeping it out of the runtime's numeric Dynamic conversions.
    for adapter in [
        hxn_gen::c_adapter(&library, "wide_core"),
        hxn_gen::hl_adapter(&library, "wide_core"),
    ] {
        assert!(adapter.contains("hxn_abi::wire::i64(out, *part)"));
        assert!(adapter.contains("input.i64()?"));
        assert!(adapter.contains("type LentYToY = unsafe extern \"C\" fn(*mut c_void, hxn_abi::Slice<'_>, *mut hxn_abi::Buf) -> Status;"));
    }
    let hl = hxn_gen::hl_adapter(&library, "wide_core");
    assert!(hl.contains("PBi_OiB_"));
    assert!(hl.contains("hxn_hl::box_bytes(hxn_hl::bytes(a0)), hxn_hl::box_i32(a0_length)"));
    assert!(hl.contains("hxn_hl::buffer(hxn_hl::call(env.cast(), &mut args).cast())"));
    let files = classes(&library);
    let class = &files[0].text;
    assert!(class.contains("f:(haxe.Int64) -> haxe.Int64"));
    assert!(class.contains("f:(String, haxe.Int64) -> String"));
    assert!(class.contains("hxn.Wire.readInt64(input)"));
    assert!(class.contains("out.addInt64(result)"));
    assert!(class.contains("hxn.Callback.failed(error)"));
}

#[test]
fn says_how_a_function_is_lent() {
    let cases = [
        (
            "pub fn a(&self, f: impl Fn(i32) -> i32) {}",
            "is lent as `impl Fn(..) -> Result<T, E>`",
        ),
        (
            "pub fn b<E>(&self, f: impl Fn(Vec<u8>) -> Result<i32, E>) {}",
            "is lent as",
        ),
        (
            "pub fn c<E>(&self, f: impl Fn(i32) -> Result<&str, E>) {}",
            "is lent as",
        ),
        (
            "pub fn j<E>(&self, f: impl Fn(String) -> Result<i32, E>) {}",
            "is lent as",
        ),
        (
            "pub fn d(&self, f: impl Iterator<Item = i32>) {}",
            "is lent as",
        ),
        (
            "pub fn e(&self, f: &dyn Fn(i32) -> i32) {}",
            "a parameter is one of",
        ),
        (
            "#[hxn(blocking)]\n    pub fn g<E>(&self, f: impl Fn() -> Result<(), E>) {}",
            "a function that waits cannot be lent",
        ),
        (
            "pub fn h<T>(&self, value: i32) {}",
            "a generic function cannot cross",
        ),
        (
            "pub fn i<'a, E>(&self, f: impl Fn() -> Result<(), E>) {}",
            "a generic function cannot cross",
        ),
    ];
    for (method, expected) in cases {
        let (line, message) = refused(method);
        assert!(message.contains(expected), "{method}: {message}");
        assert!((6..=7).contains(&line), "{method}: line {line}");
    }
}

// A library using every module layout a crate can have: a module beside the
// root, one in a directory, one inside an inline module, and one at a given
// `#[path]`.
#[test]
fn a_library_is_read_from_every_file_of_its_crate() {
    let dir = std::env::temp_dir().join(format!("hxn-gen-crate-{}", std::process::id()));
    let write = |path: &str, text: &str| {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write(
        "src/lib.rs",
        "mod beside;\nmod within;\nmod inline {\n    pub mod deep;\n}\n#[path = \"odd/place.rs\"]\nmod elsewhere;\n\n#[hxn::interface]\npub struct Root;\n",
    );
    write(
        "src/beside.rs",
        "mod child;\n\n#[hxn::interface]\npub struct Beside;\n\nuse crate::Root;\n\n#[hxn::methods]\nimpl Root {\n    pub fn depth(&self) -> i32 { 0 }\n}\n\n#[hxn::methods]\nimpl Beside {\n    pub fn root(&self, root: &Root) -> i32 { 0 }\n}\n",
    );
    write(
        "src/beside/child.rs",
        "#[hxn::interface]\npub struct Child;\n",
    );
    write(
        "src/within/mod.rs",
        "#[hxn::interface]\npub struct Within;\n",
    );
    write(
        "src/inline/deep.rs",
        "#[hxn::interface]\npub struct Deep;\n",
    );
    write(
        "src/odd/place.rs",
        "#[hxn::interface]\npub struct Elsewhere;\n\n#[hxn::methods]\nimpl Elsewhere {\n    pub fn bad(&self, value: String) {}\n}\n",
    );

    // A parse error names the file it is in.
    let error = hxn_gen::parse_crate("many", &dir.join("src/lib.rs")).unwrap_err();
    assert!(error.file.as_deref().unwrap().ends_with("place.rs"));
    assert_eq!(error.line, 6);
    assert!(
        error
            .to_string()
            .contains("place.rs:6: a parameter is one of")
    );

    write(
        "src/odd/place.rs",
        "#[hxn::interface]\npub struct Elsewhere;\n",
    );
    let (library, files) = hxn_gen::parse_crate("many", &dir.join("src/lib.rs")).unwrap();
    let names: Vec<_> = library.interfaces.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(
        names,
        ["Root", "Beside", "Child", "Within", "Deep", "Elsewhere"]
    );
    assert_eq!(files.len(), 6);
    // A block in one file adds functions to, and refers to, an interface
    // defined in another.
    let beside = &library.interfaces[1];
    assert_eq!(beside.methods[0].params[0].ty, handle("Root", false));
    assert_eq!(library.interfaces[0].methods[0].name, "depth");

    write("src/within/mod.rs", "#[hxn::interface]\npub struct Root;\n");
    let error = hxn_gen::parse_crate("many", &dir.join("src/lib.rs")).unwrap_err();
    assert!(
        error
            .message
            .contains("`Root` is marked as an interface twice")
    );

    std::fs::remove_file(dir.join("src/within/mod.rs")).unwrap();
    let error = hxn_gen::parse_crate("many", &dir.join("src/lib.rs")).unwrap_err();
    assert!(
        error
            .message
            .contains("the file of module `within` was not found")
    );
    assert!(error.file.as_deref().unwrap().ends_with("lib.rs") && error.line == 2);

    std::fs::remove_dir_all(&dir).unwrap();
}

// The fixture's manifest is committed, as a library's would be, so a change
// to its API shows up in review. To update it after changing
// tests/counter/core, run hxn-gen and copy its counter.hxn.json over.
#[test]
fn the_counter_manifest_is_current() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/counter");
    let committed = std::fs::read_to_string(format!("{root}/counter.hxn.json")).unwrap();
    let (library, files) =
        hxn_gen::parse_crate("counter", format!("{root}/core/src/lib.rs").as_ref()).unwrap();
    assert!(
        files.len() > 1,
        "the fixture keeps a module in its own file"
    );
    assert_eq!(hxn_gen::manifest(&library), committed);
    assert_eq!(
        hxn_gen::manifest(&library),
        hxn_gen::manifest(&library.clone())
    );
}

// Each example is a realistic library: its manifest is committed and
// current, and it records what its program prints. To update a manifest, run
// the example.
#[test]
fn every_example_is_one_the_generator_takes() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples");
    let mut seen = 0;
    for entry in std::fs::read_dir(root).unwrap() {
        let dir = entry.unwrap().path();
        if !dir.is_dir() {
            continue;
        }
        let name = dir.file_name().unwrap().to_str().unwrap();
        let (library, _) = hxn_gen::parse_crate(name, &dir.join("src/lib.rs")).unwrap();
        let committed = std::fs::read_to_string(dir.join(format!("{name}.hxn.json"))).unwrap();
        assert_eq!(hxn_gen::manifest(&library), committed, "{name}");
        assert!(dir.join("haxe/Main.hx").is_file(), "{name}");
        assert!(dir.join("expected.txt").is_file(), "{name}");
        seen += 1;
    }
    assert!(seen >= 3);
}

#[test]
fn a_number_crosses_as_one_of_the_two_the_boundary_has() {
    let source = "#[hxn::interface]\npub struct Gauge;\n\n#[hxn::methods]\nimpl Gauge {\n    pub fn set(&mut self, level: u8, gain: f32) {}\n    pub fn mask(&self, bits: u32) -> u32 { todo!() }\n    pub fn len(&self) -> usize { todo!() }\n    pub fn seek(&mut self, by: isize) -> Result<i16, String> { todo!() }\n}\n";
    let library = parse("meter", source).unwrap();
    let methods = &library.interfaces[0].methods;
    assert_eq!(methods[0].params[0].ty, Type::I32);
    assert_eq!(methods[0].params[0].number, Some(Number::U8));
    assert_eq!(methods[0].params[1].ty, Type::F64);
    assert_eq!(methods[1].returns_number, Some(Number::U32));
    assert_eq!(methods[3].returns, Type::I32);
    assert_eq!(methods[3].returns_number, Some(Number::I16));

    // The boundary types do not change: the adapters convert the values.
    let header = hxn_gen::c_header(&library);
    assert!(
        header.contains(
            "meter_gauge_set(hxn_handle *self, int32_t level, double gain, hxn_buf *err);"
        )
    );
    for adapter in [
        hxn_gen::c_adapter(&library, "meter_core"),
        hxn_gen::hl_adapter(&library, "meter_core"),
    ] {
        assert!(
            adapter
                .contains("this.set(u8::try_from(level).map_err(|_| Fault::Range)?, gain as f32)")
        );
        assert!(adapter.contains("Ok(this.mask(bits as u32) as i32)"));
        assert!(adapter.contains("Ok(i32::try_from(this.len()).map_err(|_| Fault::Range)?)"));
        assert!(
            adapter.contains(
                "Ok(i32::from(this.seek(isize::try_from(by).map_err(|_| Fault::Range)?)?))"
            )
        );
    }

    // Haxe sees an Int or a Float, and a UInt for `u32`.
    let files = classes(&library);
    let gauge = &files[0].text;
    assert!(gauge.contains("public function set(level:Int, gain:Float):Void"));
    assert!(gauge.contains("public function mask(bits:UInt):UInt"));
    assert!(gauge.contains("public function len():Int"));
    let manifest = hxn_gen::manifest(&library);
    assert!(manifest.contains("{ \"name\": \"level\", \"type\": \"u8\" }"));
    assert!(manifest.contains("\"returns\": \"usize\""));
}

#[test]
fn sixty_four_bits_cross_as_themselves() {
    let source = "#[hxn::interface]\npub struct Clock;\n\n#[hxn::methods]\nimpl Clock {\n    pub fn at(&self, nanos: i64) -> Result<i64, String> { todo!() }\n    pub fn id(&self, salt: u64) -> u64 { todo!() }\n}\n";
    let library = parse("time", source).unwrap();
    let methods = &library.interfaces[0].methods;
    assert_eq!(methods[0].params[0].ty, Type::I64);
    assert_eq!(methods[0].returns, Type::I64);
    assert_eq!(methods[1].params[0].number, Some(Number::U64));

    let header = hxn_gen::c_header(&library);
    assert!(
        header.contains(
            "time_clock_at(hxn_handle *self, int64_t nanos, int64_t *out, hxn_buf *err);"
        )
    );
    let glue = hxn_gen::cpp_glue(&library);
    assert!(glue.contains("inline cpp::Int64 clock_at(void *self, cpp::Int64 nanos)"));
    let c = hxn_gen::c_adapter(&library, "time_core");
    assert!(c.contains("nanos: i64, out: *mut i64, err: *mut Buf"));
    assert!(c.contains("Ok(this.id(salt as u64) as i64)"));
    let hl = hxn_gen::hl_adapter(&library, "time_core");
    assert!(hl.contains("this: *mut Managed, nanos: i64) -> i64"));
    assert!(hl.contains("\"PXhxn_handle_l_l\""));

    let native = classes(&library).pop().unwrap().text;
    assert!(
        native.contains("static function clock_at(self:hxn.Handle, nanos:haxe.Int64):haxe.Int64;")
    );
    let files = classes(&library);
    let clock = &files[0].text;
    assert!(clock.contains("public function at(nanos:haxe.Int64):haxe.Int64"));
    assert!(clock.contains("public function id(salt:haxe.Int64):haxe.Int64"));
    let manifest = hxn_gen::manifest(&library);
    assert!(manifest.contains("{ \"name\": \"nanos\", \"type\": \"i64\" }"));
    assert!(manifest.contains("\"returns\": \"u64\""));
}

const FUNCTIONS: &str = r#"
#[hxn::interface]
pub struct Shelf;

#[hxn::methods]
impl Shelf {
    pub fn count(&self) -> i32 { 0 }
}

/// How many shelves a library may have.
#[hxn::function]
pub fn limit() -> i32 { 8 }

#[hxn::function(class = "Shelf")]
pub fn merged(first: &Shelf, second: &Shelf) -> Shelf { todo!() }

#[hxn::function(class = "Paths")]
pub fn join(first: &str, second: &str) -> Result<String, String> { todo!() }

pub fn unmarked() {}
"#;

#[test]
fn a_function_outside_an_impl_is_a_static_of_a_class() {
    let library = parse("book_store", FUNCTIONS).unwrap();
    let names: Vec<_> = library
        .interfaces
        .iter()
        .map(|interface| (interface.name.as_str(), interface.namespace))
        .collect();
    // The library's own class and the one named on the attribute exist only
    // to hold functions; the third joins an existing interface.
    assert_eq!(
        names,
        [("Shelf", false), ("BookStore", true), ("Paths", true)]
    );
    let shelf = &library.interfaces[0];
    assert_eq!(shelf.methods.len(), 2);
    assert!(!shelf.methods[0].free && shelf.methods[1].free);
    assert_eq!(
        library.interfaces[1].methods[0].docs,
        ["How many shelves a library may have."]
    );

    // An adapter calls them by their path at the crate's root.
    for adapter in [
        hxn_gen::c_adapter(&library, "store_core"),
        hxn_gen::hl_adapter(&library, "store_core"),
    ] {
        assert!(adapter.contains("use store_core as hxn_library;"));
        assert!(adapter.contains("use store_core::Shelf;"));
        assert!(adapter.contains("Ok(hxn_library::limit())"));
        assert!(adapter.contains("hxn_library::merged(&first, &second)"));
        assert!(adapter.contains("hxn_library::join("));
        assert!(adapter.contains("fn hxn_book_store_paths_join("));
        // Such a class is never instantiated, so it has no drop function.
        assert!(adapter.contains("fn hxn_book_store_shelf_drop("));
        assert!(!adapter.contains("book_store_paths_drop"));
        assert!(!adapter.contains("book_store_book_store_drop"));
    }
    let header = hxn_gen::c_header(&library);
    assert!(
        header.contains("hxn_status hxn_book_store_book_store_limit(int32_t *out, hxn_buf *err);")
    );
    assert!(!header.contains("book_store_paths_close"));
    let glue = hxn_gen::cpp_glue(&library);
    assert!(glue.contains("inline int book_store_limit()"));
    assert!(!glue.contains("paths_close"));

    let files = classes(&library);
    let paths: Vec<_> = files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(paths[..3], ["Shelf.hx", "BookStore.hx", "Paths.hx"]);
    assert!(
        files[0]
            .text
            .contains("public static function merged(first:Shelf, second:Shelf):Shelf")
    );
    let store = &files[1].text;
    assert!(store.contains("class BookStore {"));
    assert!(store.contains("/** How many shelves a library may have. **/"));
    assert!(store.contains("public static function limit():Int"));
    for part in ["hxnRaw", "hxnAdopt", "close", "hxnFinalize"] {
        assert!(!store.contains(part), "{part}");
    }
    assert!(
        files[2]
            .text
            .contains("public static function join(first:String, second:String):String")
    );
    let native = classes(&library).pop().unwrap().text;
    assert!(native.contains("static function paths_join(first:String, second:String):String;"));
    assert!(!native.contains("paths_close"));

    let manifest = hxn_gen::manifest(&library);
    assert_eq!(manifest.matches("\"namespace\": true").count(), 2);
}

#[test]
fn says_what_a_function_outside_an_impl_cannot_be() {
    let cases = [
        ("#[hxn::function]\nfn hidden() {}", "has to be `pub`"),
        (
            "#[hxn::function]\npub fn new() -> Thing { todo!() }",
            "has another name",
        ),
        (
            "#[hxn::function(class = \"Thing\")]\npub fn size() -> i32 { 0 }",
            "`Thing` already has a function named `size`",
        ),
        (
            "#[hxn::function]\npub fn twice() {}\n#[hxn::function]\npub fn twice() {}",
            "already has a function named `twice`",
        ),
        (
            "#[hxn::function(class = \"tools\")]\npub fn a() {}",
            "the name a Haxe class can have",
        ),
        (
            "#[hxn::function(on = \"Tools\")]\npub fn b() {}",
            "expected `#[hxn::function]`",
        ),
        (
            "#[hxn::function(class = \"Memory\")]\npub fn c() {}",
            "a name the adapters use",
        ),
        ("#[hxn::function]\npub fn d<T>(value: T) {}", "generic"),
    ];
    for (function, expected) in cases {
        let source = format!(
            "#[hxn::interface]\npub struct Thing;\n\n#[hxn::methods]\nimpl Thing {{\n    pub fn size(&self) -> i32 {{ 0 }}\n}}\n\n{function}\n"
        );
        let error = parse("thing", &source).unwrap_err();
        assert!(
            error.message.contains(expected),
            "{function}: {}",
            error.message
        );
    }
    // A library may consist only of functions.
    let only = parse(
        "maths",
        "#[hxn::function]\npub fn double(value: i32) -> i32 { value * 2 }\n",
    )
    .unwrap();
    assert_eq!(only.interfaces[0].name, "Maths");
    assert!(hxn_gen::hl_adapter(&only, "maths").contains("Ok(hxn_library::double(value))"));
}

// The classes are the same on every runtime: only the native class's
// implementation, which hxn.Native writes, differs. A CPPIA script compiles
// against them too and calls those its host contains.
#[test]
fn no_class_names_a_runtimes_types() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/counter");
    let (library, _) =
        hxn_gen::parse_crate("counter", format!("{root}/core/src/lib.rs").as_ref()).unwrap();
    let files = classes(&library);
    for interface in &library.interfaces {
        let path = format!("{}.hx", interface.name);
        assert!(files.iter().any(|file| file.path == path), "{path}");
    }
    for file in &files {
        for runtime in ["hl.", "cpp.", "__cpp__", "@:hlNative", "@:native("] {
            assert!(
                !file.text.contains(runtime),
                "{} names `{runtime}`",
                file.path
            );
        }
    }
    let native = files.last().unwrap();
    assert_eq!(native.path, "HxnCounterNative.hx");
    assert!(
        native
            .text
            .contains("@:build(hxn.Native.library(\"counter\"))")
    );
}

// An async function runs after the call that starts it has returned: the
// host gets a future, and the task owns all its arguments.
#[test]
fn an_async_function_is_a_future_of_what_it_gives() {
    let source = r#"
#[hxn::interface]
pub struct Thing;

#[hxn::interface(shared)]
pub struct Band;

#[hxn::methods]
impl Thing {
    pub async fn count(limit: u8, name: &str, data: &[u8]) -> Result<i32, String> { todo!() }
    pub async fn rest() {}
    pub async fn spend(self) -> String { todo!() }
}

#[hxn::methods]
impl Band {
    pub async fn play(&self, with: &Band, after: Option<Arc<Band>>) -> Arc<Band> { todo!() }
}
"#;
    let library = parse("thing", source).unwrap();
    let thing = &library.interfaces[0];
    let count = &thing.methods[0];
    assert!(count.asynchronous && count.fallible);
    assert_eq!(count.returns, Type::Future(Box::new(Type::I32)));
    assert_eq!(count.returns_number, None);
    let rest = &thing.methods[1];
    assert!(rest.asynchronous && !rest.fallible);
    assert_eq!(rest.returns, Type::Future(Box::new(Type::Void)));

    let manifest = hxn_gen::manifest(&library);
    assert_eq!(manifest.matches("\"async\": true").count(), 4);
    assert!(!manifest.contains("\"fallible\": true"), "{manifest}");
    assert!(manifest.contains("\"returns\": \"future<void>\""));

    for adapter in [
        hxn_gen::c_adapter(&library, "thing"),
        hxn_gen::hl_adapter(&library, "thing"),
    ] {
        // Converted, and rejected if it does not fit, before the task starts.
        assert!(
            adapter.contains("let limit = u8::try_from(limit)"),
            "{adapter}"
        );
        assert!(adapter.contains("let name = String::from("));
        assert!(adapter.contains("let data = <[u8]>::to_vec("));
        assert!(
            adapter.contains(
                "hxn_future::spawn(async move { Thing::count(limit, &name, &data).await })"
            )
        );
        assert!(adapter.contains(
            "hxn_future::spawn(async move { Thing::rest().await; Ok::<_, hxn_future::Failure>(()) })"
        ));
        assert!(adapter.contains("Ok::<_, hxn_future::Failure>(this.spend().await)"));
        // The object is taken out, so it is closed whatever the task does.
        assert!(adapter.contains(".take()?.ok_or(Fault::Closed)?;"));
        assert!(adapter.contains("this.spend().await"));
        // An `Arc` clone for each object, and none where there is no object.
        assert!(adapter.contains("let this = Arc::clone(&this);"));
        assert!(adapter.contains("let with = Arc::clone(&with);"));
        assert!(adapter.contains("let after = after.as_deref().cloned();"));
        assert!(adapter.contains("this.play(&with, after).await"));
    }
    for class in [
        &classes(&library)[0],
        &classes(&library)[0],
        &classes(&library)[0],
    ] {
        assert!(
            class
                .text
                .contains("public static function count(limit:Int, name:String, data:haxe.io.Bytes):hxn.Future<Int>"),
            "{}",
            class.text
        );
        assert!(
            class
                .text
                .contains("public static function rest():hxn.Future<hxn.Unit>")
        );
        assert!(
            class
                .text
                .contains("public function spend():hxn.Future<String>")
        );
    }

    let refused = [
        ("pub async fn new() -> Self { Self }", "`new` is not async"),
        (
            "pub async fn read(&self) {}",
            "cannot borrow the object: take `self`, or mark the interface `shared`",
        ),
        (
            "pub async fn write(&mut self) {}",
            "cannot borrow the object",
        ),
        (
            "pub async fn with(other: &Thing) {}",
            "cannot take an object, which is lent for the call: `other`",
        ),
        (
            "pub async fn tune(other: &mut Thing) {}",
            "cannot take an object",
        ),
        (
            "pub async fn watch(cell: &AtomicI32) {}",
            "cannot take a cell",
        ),
        (
            "pub async fn each<E>(f: impl Fn(i32) -> Result<i32, E>) {}",
            "cannot take a function",
        ),
        (
            "pub async fn fill(data: &mut [u8]) {}",
            "cannot take bytes to write into",
        ),
        (
            "#[hxn(blocking)]\n    pub async fn wait() {}",
            "an async function does not wait",
        ),
        (
            "pub async fn twice() -> Future<i32> { todo!() }",
            "return the value, not a Future of it",
        ),
        (
            "pub async fn band() -> Band { todo!() }",
            "given in its `Arc`: `Arc<Band>`",
        ),
        (
            "pub async fn wide() -> u128 { 0 }",
            "a future carries one of",
        ),
    ];
    for (method, expected) in refused {
        let source = format!(
            "#[hxn::interface]\npub struct Thing;\n\n#[hxn::interface(shared)]\npub struct Band;\n\n#[hxn::methods]\nimpl Thing {{\n    {method}\n}}\n"
        );
        let error = parse("thing", &source).unwrap_err();
        assert!(
            error.message.contains(expected),
            "{method}: {}",
            error.message
        );
    }
}

#[test]
fn a_result_over_time_carries_bytes_and_sixty_four_bits() {
    let source = r#"
#[hxn::interface]
pub struct Thing;

#[hxn::methods]
impl Thing {
    pub fn stamp() -> Future<i64> { todo!() }
    pub fn frames() -> Stream<Vec<u8>> { todo!() }
    pub fn count() -> Signal<i64> { todo!() }
}
"#;
    let library = parse("thing", source).unwrap();
    let methods = &library.interfaces[0].methods;
    assert_eq!(methods[0].returns, Type::Future(Box::new(Type::I64)));
    assert_eq!(methods[1].returns, Type::Stream(Box::new(Type::Bytes)));
    assert_eq!(methods[2].returns, Type::Signal(Box::new(Type::I64)));

    let c = hxn_gen::c_adapter(&library, "thing");
    assert!(
        c.contains("fn hxn_thing_future_take_long(this: RawHandle, out: *mut i64, err: *mut Buf)")
    );
    assert!(
        c.contains("fn hxn_thing_stream_next_bytes(this: RawHandle, out: *mut Buf, err: *mut Buf)")
    );
    let header = hxn_gen::c_header(&library);
    assert!(
        header.contains("thing_future_take_long(hxn_handle *self, int64_t *out, hxn_buf *err);")
    );
    assert!(
        header.contains("thing_signal_get_long(hxn_handle *self, int64_t *out, hxn_buf *err);")
    );
    // HashLink's bytes come with their length through a last parameter.
    let hl = hxn_gen::hl_adapter(&library, "thing");
    assert!(hl.contains(
        "fn hxn_thing_stream_next_bytes(this: *mut Managed, out: *mut i32) -> *mut vbyte"
    ));
    assert!(hl.contains("\"PXhxn_handle_Ri_B\""), "{hl}");
    assert!(hl.contains("\"PXhxn_handle__l\""));
    let class = &classes(&library)[0];
    assert!(
        class
            .text
            .contains("public static function frames():hxn.Stream<haxe.io.Bytes>")
    );
    assert!(
        class
            .text
            .contains("public static function count():hxn.Signal<haxe.Int64>")
    );

    // A signal is read any number of times, and bytes are transferred once.
    let refused = source.replace("Signal<i64>", "Signal<Vec<u8>>");
    assert!(
        parse("thing", &refused)
            .unwrap_err()
            .message
            .contains("a signal carries one of")
    );
}

// Text is passed to a Haxe callback borrowed for the call, and is returned
// owned by the library.
#[test]
fn a_lent_function_takes_and_gives_text() {
    let source = r#"
#[hxn::interface]
pub struct Thing;

#[hxn::methods]
impl Thing {
    pub fn name<E>(&self, f: impl Fn(&str, bool) -> Result<String, E>) -> Result<String, E> { todo!() }
}
"#;
    let library = parse("thing", source).unwrap();
    assert_eq!(
        library.interfaces[0].methods[0].params[0].ty,
        Type::Lent {
            params: vec![Type::Str, Type::Bool],
            returns: Box::new(Type::Str),
        }
    );
    for adapter in [
        hxn_gen::c_adapter(&library, "thing"),
        hxn_gen::hl_adapter(&library, "thing"),
    ] {
        assert!(adapter.contains(
            "type LentSBToS = unsafe extern \"C\" fn(*mut c_void, hxn_abi::Slice<'_>, i32, *mut hxn_abi::Buf) -> Status;"
        ));
        assert!(adapter.contains(
            "unsafe fn call_sb_to_s(callback: &Callback<LentSBToS>, a0: &str, a1: bool) -> Result<String, hxn_abi::Failure>"
        ));
        assert!(adapter.contains("this.name(|a0, a1| call_sb_to_s(&f, a0, a1))"));
    }
    let hl = hxn_gen::hl_adapter(&library, "thing");
    assert!(hl.contains("let Ok(a0) = a0.as_str() else {"));
    assert!(hl.contains("hxn_hl::box_bytes(hxn_hl::utf16(a0)), hxn_hl::box_bool(a1 != 0)"));
    assert!(hl.contains("PBb_OBi_"), "{hl}");
    let glue = hxn_gen::cpp_glue(&library);
    assert!(
        glue.contains(
            "inline hxn_status lent_sb_to_s(void *env, hxn_slice a0, int a1, hxn_buf *out)"
        )
    );
    assert!(glue.contains("Dynamic((hx::Object *)env)(hxn::text(a0), a1 != 0)"));
    assert!(glue.contains("hxn::give_text((::String)result, out)"));

    // The guard takes text as a string; hxn.Native converts HashLink's VM
    // bytes to it.
    let class = &classes(&library)[0].text;
    assert!(class.contains("public function name(f:(String, Bool) -> String):String"));
    assert!(class.contains("var fGuarded = function(a0:String, a1:Bool):Null<String>"));
    assert!(class.contains("a function lent to a library returned null"));
    let native = classes(&library).pop().unwrap().text;
    assert!(native.contains("f:(String, Bool) -> Null<String>):String;"));
}

// Bytes are passed to a Haxe callback the same way as text. An object is
// transferred to it: a borrowed one could be kept past the call.
#[test]
fn a_lent_function_takes_bytes_and_is_given_objects() {
    let source = r#"
#[hxn::interface]
pub struct Thing;

#[hxn::interface(shared)]
pub struct Band;

#[hxn::methods]
impl Thing {
    pub fn each<E>(f: impl FnMut(&[u8], Thing) -> Result<(), E>) -> Result<(), E> { todo!() }
    pub fn join<E>(f: impl Fn(&[u8], Arc<Band>) -> Result<(), E>) -> Result<(), E> { todo!() }
}
"#;
    let library = parse("thing", source).unwrap();
    assert_eq!(
        library.interfaces[0].methods[0].params[0].ty,
        Type::Lent {
            params: vec![Type::Bytes, handle("Thing", false)],
            returns: Box::new(Type::Void),
        }
    );
    // One shape for both: at the boundary an object is a pointer.
    let c = hxn_gen::c_adapter(&library, "thing");
    assert_eq!(c.matches("type LentYOToV = ").count(), 1);
    assert!(c.contains(
        "type LentYOToV = unsafe extern \"C\" fn(*mut c_void, hxn_abi::Slice<'_>, *mut c_void, *mut i32) -> Status;"
    ));
    assert!(c.contains("Thing::each(|a0, a1| call_yo_to_v(&f, a0, Handle::into_raw(a1).cast()))"));
    let hl = hxn_gen::hl_adapter(&library, "thing");
    assert!(hl.contains("Thing::join(|a0, a1| call_yo_to_v(&f, a0, hxn_hl::manage(a1).cast()))"));
    assert!(hl.contains("hxn_hl::box_bytes(hxn_hl::bytes(a0)), hxn_hl::box_i32(a0_length), hxn_hl::box_bytes(a1.cast())"));
    assert!(hl.contains("let mut args: [*mut vdynamic; 3]"));
    assert!(hl.contains("PBiB_b"), "{hl}");
    // The primitive that restores the type of a pointer to an object passed
    // to a callback.
    assert!(hl.contains(
        "pub extern \"C\" fn hxn_thing_thing_adopt_lent(raw: *mut vbyte) -> *mut Managed"
    ));
    assert!(hl.contains("\"PB_Xhxn_handle_\""));
    assert!(hl.contains("thing_band_adopt_lent"));
    let glue = hxn_gen::cpp_glue(&library);
    assert!(
        glue.contains(
            "inline hxn_status lent_yo_to_v(void *env, hxn_slice a0, void *a1, int *out)"
        )
    );
    assert!(glue.contains("(hxn::bytes(a0), cpp::Pointer<void>(a1))"));

    // The guard gives each object it is passed an owner before anything can
    // throw; hxn.Native gives HashLink's pointer a type through the export
    // the declaration names.
    let class = &classes(&library)[0].text;
    assert!(class.contains("public static function each(f:(haxe.io.Bytes, Thing) -> Void):Void"));
    assert!(class.contains("var fGuarded = function(a0:haxe.io.Bytes, a1:hxn.Handle):Bool"));
    assert!(class.contains("var o1 = Thing.hxnAdopt(a1);"));
    assert!(class.contains("f(a0, o1)"));
    assert!(class.contains("var o1 = Band.hxnAdopt(a1);"));
    let native = classes(&library).pop().unwrap().text;
    assert!(native.contains("@:hxn.given(\"f.1\", \"thing_adopt_lent\")"));
    assert!(native.contains("@:hxn.given(\"f.1\", \"band_adopt_lent\")"));

    for (taken, expected) in [
        ("&Thing", "an object to keep, not one to borrow"),
        ("Band", "given in its `Arc`: `Arc<Band>`"),
        ("Arc<Thing>", "needs `Thing` marked"),
    ] {
        let source = source.replace("Arc<Band>", taken);
        let error = parse("thing", &source).unwrap_err();
        assert!(
            error.message.contains(expected),
            "{taken}: {}",
            error.message
        );
    }
}

// Plain data is passed by value: an enum as its integer value, and a record,
// an option or a list as bytes both sides serialize in the same order.
#[test]
fn data_crosses_by_value() {
    let source = r#"
/// How loud.
#[hxn::data]
pub enum Mode { Quiet = 3, Loud = 9, Off }

#[hxn::data]
pub struct Point { pub x: f64, pub y: f64 }

#[hxn::data]
pub struct Options {
    pub label: String,
    pub small: u8,
    pub mode: Mode,
    pub at: Point,
    /// May be left out.
    pub note: Option<String>,
    pub path: Vec<Point>,
}

#[hxn::interface]
pub struct Thing;

#[hxn::methods]
impl Thing {
    pub fn open(options: &Options, mode: Mode) -> Options { todo!() }
    pub fn find(points: &[Point], limit: Option<i32>) -> Option<Point> { todo!() }
    pub fn names() -> Vec<String> { todo!() }
    pub fn mode(&self) -> Result<Mode, String> { todo!() }
    pub async fn later(options: Options) -> i32 { todo!() }
    #[hxn(blocking)]
    pub fn settle(&self, mode: Mode) -> Result<i32, String> { todo!() }
}
"#;
    let library = parse("thing", source).unwrap();
    assert_eq!(library.enums[0].name, "Mode");
    let values: Vec<i32> = library.enums[0].variants.iter().map(|v| v.value).collect();
    assert_eq!(values, [3, 9, 10]);
    let options = &library.records[1];
    assert_eq!(options.fields[1].ty, hxn_gen::Data::Number(Number::U8));
    assert_eq!(
        options.fields[5].ty,
        hxn_gen::Data::List(Box::new(hxn_gen::Data::Record(String::from("Point"))))
    );
    // A function's data parameter and return types are recorded beside their
    // wire types.
    let open = &library.interfaces[0].methods[0];
    assert_eq!(
        (&open.params[0].ty, open.params[0].borrowed),
        (&Type::Bytes, true)
    );
    assert_eq!(
        (&open.params[1].ty, open.params[1].borrowed),
        (&Type::I32, false)
    );
    assert_eq!(open.returns, Type::Bytes);
    assert_eq!(
        open.returns_data,
        Some(hxn_gen::Data::Record(String::from("Options")))
    );

    for adapter in [
        hxn_gen::c_adapter(&library, "thing"),
        hxn_gen::hl_adapter(&library, "thing"),
    ] {
        assert!(
            adapter.contains("use thing::{Thing, Point, Options, Mode};"),
            "{adapter}"
        );
        assert!(adapter.contains(
            "fn hxn_read_options(input: &mut hxn_abi::wire::Reader) -> Result<Options, Fault>"
        ));
        assert!(adapter.contains("small: u8::try_from(input.i32()?).map_err(|_| Fault::Range)?,"));
        assert!(adapter.contains("mode: hxn_read_mode(input.i32()?)?,"));
        assert!(adapter.contains("at: hxn_read_point(input)?,"));
        assert!(adapter.contains("note: if input.bool()? { Some(input.text()?) } else { None },"));
        // An enum is matched by name both ways, never transmuted.
        assert!(adapter.contains("value if value == Mode::Loud as i32 => Ok(Mode::Loud),"));
        assert!(adapter.contains("_ => Err(Fault::Range),"));
        assert!(adapter.contains("Mode::Off => Mode::Off as i32,"));
        // Deserialized with no bytes left over, and passed by value or by
        // reference as the function declares.
        assert!(adapter.contains("let value = hxn_read_options(input)?; input.end()?; value };"));
        assert!(adapter.contains("let mode = hxn_read_mode(mode)?;"));
        assert!(adapter.contains("Thing::open(&options, mode)"));
        assert!(adapter.contains("Thing::find(&points, limit)"));
        assert!(adapter.contains("hxn_write_mode(&this.mode()?)"));
        // An async function owns its data arguments.
        assert!(adapter.contains("hxn_future::spawn(async move { Ok::<_, hxn_future::Failure>(Thing::later(options).await) })"));
    }
    let c = hxn_gen::c_adapter(&library, "thing");
    assert!(c.contains(
        "fn hxn_thing_thing_open(options: Slice<'_>, mode: i32, out: *mut Buf, err: *mut Buf)"
    ));
    let hl = hxn_gen::hl_adapter(&library, "thing");
    // A blocking call decodes its data before the closure, whose `?` converts
    // only the function's own error.
    assert!(
        hl.contains("hxn_hl::blocking(|| this.settle(mode))?"),
        "{hl}"
    );
    assert!(hl.contains("fn hxn_thing_thing_open(options: *mut vbyte, hxn_options_length: i32, mode: i32, out: *mut i32) -> *mut vbyte"));

    // The Haxe classes of data are plain Haxe, the same for every runtime.
    let hl_files = classes(&library);
    let file = |name: &str| {
        hl_files
            .iter()
            .find(|file| file.path == name)
            .unwrap_or_else(|| panic!("no {name}"))
            .text
            .clone()
    };
    let mode = file("Mode.hx");
    assert!(mode.contains("/** How loud. **/\nenum abstract Mode(Int) from Int to Int {\n\tvar Quiet = 3;\n\tvar Loud = 9;\n\tvar Off = 10;\n}"));
    let record = file("Options.hx");
    assert!(record.contains("@:structInit class Options {"));
    assert!(
        record.contains("\tpublic var small:Int;\n\tpublic var mode:Mode;\n\tpublic var at:Point;")
    );
    assert!(record.contains("\t/** May be left out. **/\n\tpublic var note:Null<String> = null;"));
    assert!(record.contains("\tpublic var path:Array<Point>;"));
    assert!(record.contains("hxn.Wire.text(out, label);"));
    assert!(record.contains("throw new haxe.Exception(\"null where a Point is needed\");"));
    assert!(record.contains(
        "var path:Array<Point> = [for (_ in 0...input.readInt32()) Point.hxnRead(input)];"
    ));
    let files = classes(&library);
    for name in ["Mode.hx", "Point.hx", "Options.hx"] {
        let other = files.iter().find(|file| file.path == name).unwrap();
        assert_eq!(other.text, file(name), "{name}");
    }
    let thing = file("Thing.hx");
    assert!(thing.contains("public static function open(options:Options, mode:Mode):Options {"));
    assert!(thing.contains(
        "public static function find(points:Array<Point>, limit:Null<Int>):Null<Point> {"
    ));
    assert!(thing.contains("public static function names():Array<String> {"));
    assert!(thing.contains("public function mode():Mode"));
    assert!(thing.contains("return Options.hxnRead(input);"));

    let manifest = hxn_gen::manifest(&library);
    assert!(manifest.contains("\"enums\": ["));
    assert!(manifest.contains("{ \"name\": \"Off\", \"value\": 10 }"));
    assert!(manifest.contains("{ \"name\": \"path\", \"type\": \"list<Point>\" }"));
    assert!(manifest.contains("{ \"name\": \"points\", \"type\": \"list<Point>\" }, { \"name\": \"limit\", \"type\": \"option<i32>\" }"));
    assert!(manifest.contains("\"returns\": \"option<Point>\""));

    let refused = [
        (
            "#[hxn::data]\nstruct Hidden { pub x: i32 }",
            "data has to be `pub`",
        ),
        (
            "#[hxn::data]\npub struct Wrapped<T> { pub x: T }",
            "generic data cannot cross",
        ),
        (
            "#[hxn::data]\npub struct Tuple(pub i32);",
            "a struct of named fields",
        ),
        (
            "#[hxn::data]\npub struct Private { x: i32 }",
            "every field of data is `pub`",
        ),
        (
            "#[hxn::data]\npub struct Odd { pub x: Thing }",
            "a field of data is one of",
        ),
        (
            "#[hxn::data]\npub struct Sized { pub x: usize }",
            "give a field of data a width",
        ),
        (
            "#[hxn::data]\npub enum Holds { One(Thing) }",
            "a field of data is one of",
        ),
        (
            "#[hxn::data]\npub enum Numbered { One(i32) = 1 }",
            "a variant is given a number only in an enum whose variants all hold nothing",
        ),
        (
            "#[hxn::data]\npub enum Keyed { One(HashMap<bool, i32>) }",
            "a map keyed by",
        ),
        (
            "#[hxn::data]\npub enum Event { One(i32) }\n#[hxn::data]\npub struct EventWire { pub x: i32 }",
            "`EventWire` is the class that writes and reads `Event`",
        ),
        (
            "#[hxn::data]\npub enum Twice { One = 1, Other = 1 }",
            "two variants are 1",
        ),
        (
            "#[hxn::data]\npub enum Sum { One = 1 + 1 }",
            "a variant's number is written",
        ),
        ("#[hxn::data]\npub enum Empty {}", "no variants"),
        (
            "#[hxn::data]\npub struct Thing { pub x: i32 }",
            "`Thing` is marked twice",
        ),
    ];
    for (item, expected) in refused {
        let source = format!("#[hxn::interface]\npub struct Thing;\n\n{item}\n");
        let error = parse("thing", &source).unwrap_err();
        assert!(
            error.message.contains(expected),
            "{item}: {}",
            error.message
        );
    }
}

fn text_of(files: &[hxn_gen::File], path: &str) -> String {
    files
        .iter()
        .find(|file| file.path == path)
        .unwrap_or_else(|| panic!("no {path}"))
        .text
        .clone()
}

#[test]
fn streams_carry_typed_terminal_errors() {
    let library = parse(
        "thing",
        r#"
#[hxn::data] pub enum FeedError { Stopped(String) }
#[hxn::data] pub struct OtherError { pub code: i32 }
#[hxn::interface] pub struct Thing;
#[hxn::interface] pub struct Counter;
#[hxn::interface(shared)] pub struct Pot;
#[hxn::methods] impl Thing {
    pub fn feed() -> Stream<Result<i32, FeedError>> { todo!() }
    pub fn other() -> Stream<Result<i32, OtherError>> { todo!() }
    pub fn plain() -> Stream<i32> { todo!() }
    pub fn bytes() -> Stream<Result<Vec<u8>, FeedError>> { todo!() }
    pub fn unit() -> Stream<Result<(), FeedError>> { todo!() }
    pub fn objects() -> Stream<Result<Counter, FeedError>> { todo!() }
    pub fn batches() -> Stream<Result<Vec<Counter>, FeedError>> { todo!() }
    pub fn optional() -> Stream<Result<Option<Counter>, FeedError>> { todo!() }
    pub fn shared() -> Stream<Result<Arc<Pot>, FeedError>> { todo!() }
    pub fn startup() -> Result<Stream<Result<i32, FeedError>>, OtherError> { todo!() }
}
"#,
    )
    .unwrap();
    assert_eq!(
        library
            .errors()
            .iter()
            .map(|error| error.name())
            .collect::<Vec<_>>(),
        ["FeedError", "OtherError"]
    );
    let manifest = hxn_gen::manifest(&library);
    assert!(manifest.contains("stream<result<i32, FeedError>>"));
    for adapter in [
        hxn_gen::c_adapter(&library, "thing_core"),
        hxn_gen::hl_adapter(&library, "thing_core"),
    ] {
        assert!(adapter.contains("this.next_result::<i32, FeedError>(hxn_thrown_feed_error)"));
        assert!(adapter.contains("this.next_result::<Arc<Pot>, FeedError>(hxn_thrown_feed_error)"));
        assert!(adapter.contains("stream_next_result_int_feed_error"));
        assert!(adapter.contains("stream_next_result_int_other_error"));
        assert!(adapter.contains("stream_next_int"));
        assert!(adapter.contains("stream_next_counter"));
    }
    let files = classes(&library);
    let thing = text_of(&files, "Thing.hx");
    assert!(thing.contains("function feed():hxn.Stream<Int>"));
    assert!(thing.contains("function unit():hxn.Stream<hxn.Unit>"));
    assert!(thing.contains("function batches():hxn.Stream<Array<Counter>>"));
    assert!(thing.contains("function optional():hxn.Stream<Null<Counter>>"));
    assert!(thing.contains("function shared():hxn.Stream<Pot>"));
    assert!(files.iter().any(|file| file.path == "FeedException.hx"));
    let files = classes(&library);
    let stream = text_of(&files, "HxnThingStream.hx");
    assert!(stream.contains("ofResultIntFeedError"));
    assert!(stream.contains("catch (error:haxe.Exception) throw HxnThingThrown.typed(error)"));
    assert!(stream.contains("ofCounter"));
    for (source, expected) in [
        ("Stream<Result<i32, String>>", "a stream Result error names"),
        (
            "Stream<Result<i32, Option<FeedError>>>",
            "a stream Result error names",
        ),
        (
            "Stream<Result<Result<i32, FeedError>, FeedError>>",
            "a stream carries",
        ),
        (
            "Future<Result<i32, FeedError>>",
            "a carried Result is supported by Stream",
        ),
        (
            "Signal<Result<i32, FeedError>>",
            "a carried Result is supported by Stream",
        ),
    ] {
        let source = format!(
            "#[hxn::data] pub enum FeedError {{ Stopped }} #[hxn::interface] pub struct Thing; #[hxn::methods] impl Thing {{ pub fn bad() -> {source} {{ todo!() }} }}"
        );
        let error = parse("thing", &source).unwrap_err();
        assert!(
            error.message.contains(expected),
            "{source}: {}",
            error.message
        );
    }
    let clash = parse(
        "thing",
        r#"
#[hxn::data] pub enum FeedError { Stopped }
#[hxn::interface] pub struct ResultIntFeedError;
#[hxn::methods] impl ResultIntFeedError {
    pub fn first() -> Stream<Result<i32, FeedError>> { todo!() }
    pub fn second() -> Stream<ResultIntFeedError> { todo!() }
}
"#,
    )
    .unwrap_err();
    assert!(clash.message.contains("taken by calls of one name"));
}

#[test]
fn record_defaults_are_materialized_in_rust() {
    let library = parse(
        "thing",
        r#"
#[hxn::data] pub struct Options {
    pub name: String,
    #[hxn(default)] pub retries: i32,
    #[hxn(default)] pub enabled: bool,
    #[hxn(default)] pub tags: Vec<String>,
    #[hxn(default = "defaults::point")] pub origin: Point,
    pub note: Option<String>,
}
#[hxn::data] pub struct Point { pub x: f64, pub y: f64 }
#[hxn::interface] pub struct Thing;
#[hxn::methods] impl Thing {
    pub fn values(value: Options) -> Options { todo!() }
}
"#,
    )
    .unwrap();
    let defaults = &library.records[0].fields;
    assert_eq!(defaults[0].default, None);
    assert_eq!(defaults[1].default, Some(hxn_gen::FieldDefault::Trait));
    assert_eq!(
        defaults[4].default,
        Some(hxn_gen::FieldDefault::Function("defaults::point".into()))
    );
    for adapter in [
        hxn_gen::c_adapter(&library, "thing_core"),
        hxn_gen::hl_adapter(&library, "thing_core"),
    ] {
        assert!(adapter.contains(
            "retries: if input.bool()? { input.i32()? } else { std::default::Default::default() }"
        ));
        assert!(adapter.contains("origin: if input.bool()? { hxn_read_point(input)? } else { hxn_library::defaults::point() }"));
        assert!(
            adapter.contains("hxn_abi::wire::bool(out, true); hxn_abi::wire::i32(out, *part);")
        );
    }
    let files = classes(&library);
    let options = text_of(&files, "Options.hx");
    assert!(options.contains("public var retries:Null<Int> = null;"));
    assert!(options.contains("public var enabled:Null<Bool> = null;"));
    assert!(options.contains("public var tags:Null<Array<String>> = null;"));
    assert!(options.contains("public var origin:Null<Point> = null;"));
    assert!(options.contains("public var name:String;"));
    assert!(options.contains("if (retries == null)"));
    assert!(options.contains(
        "var retries:Null<Int> = (input.readByte() == 0 ? null : input.readInt32() : Null<Int>);"
    ));
    let manifest = hxn_gen::manifest(&library);
    assert!(manifest.contains(r#"{ "name": "retries", "type": "i32", "default": true }"#));
    assert!(
        manifest.contains(r#"{ "name": "origin", "type": "Point", "default": "defaults::point" }"#)
    );
    assert!(manifest.contains(r#"{ "name": "note", "type": "option<str>" }"#));
}

#[test]
fn invalid_record_defaults_are_refused_at_the_field() {
    let cases = [
        ("#[hxn(default, default)] pub x: i32", "only one default"),
        (
            "#[hxn(default)] #[hxn(default)] pub x: i32",
            "only one default",
        ),
        ("#[hxn(default)] #[hxn()] pub x: i32", "expected `default`"),
        ("#[hxn()] pub x: i32", "expected `default`"),
        ("#[hxn(unknown)] pub x: i32", "expected `default`"),
        ("#[hxn(default = 7)] pub x: i32", "expected string literal"),
        (
            "#[hxn(default = \"make()\")] pub x: i32",
            "unexpected token",
        ),
        (
            "#[hxn(default = \"crate::make\")] pub x: i32",
            "relative to the library root",
        ),
        (
            "#[hxn(default = \"::std::default::Default::default\")] pub x: i32",
            "relative to the library root",
        ),
        (
            "#[hxn(default = \"make::<i32>\")] pub x: i32",
            "relative to the library root",
        ),
        (
            "#[hxn(default)] pub x: Option<String>",
            "Option field already uses None",
        ),
        (
            "#[hxn(default)] pub x: Box<Option<String>>",
            "Option field already uses None",
        ),
    ];
    for (field, expected) in cases {
        let error = parse(
            "thing",
            &format!("#[hxn::data]\npub struct Options {{\n{field}\n}}"),
        )
        .unwrap_err();
        assert_eq!(error.line, 3, "{field}");
        assert!(
            error.message.contains(expected),
            "{field}: {}",
            error.message
        );
    }
    for variant in ["One(#[hxn(default)] i32)", "One { #[hxn(default)] x: i32 }"] {
        let error = parse(
            "thing",
            &format!("#[hxn::data] pub enum Event {{ {variant} }}"),
        )
        .unwrap_err();
        assert!(error.message.contains("not an enum variant field"));
    }
}

#[test]
fn tuples_keep_their_position_types_and_arity() {
    let library = parse("thing", r#"
#[hxn::data] pub struct Data { pub pair: (String, i32), pub flags: Vec<(bool,)> }
#[hxn::interface] pub struct Thing;
#[hxn::methods] impl Thing {
    pub fn values(value: &Data) -> (String, i32) { todo!() }
    pub fn one(value: (bool,)) -> (bool,) { todo!() }
    pub fn first() -> Future<((bool,), i32)> { todo!() }
    pub fn second() -> Future<(bool, (i32,))> { todo!() }
    pub fn callback<E>(f: impl Fn((String, i32)) -> Result<(i32, String), E>) -> (i32, String) { todo!() }
}
"#).unwrap();
    assert_eq!(
        library.interfaces[0].methods[0].returns_name(),
        "tuple<str, i32>"
    );
    assert_eq!(
        library.interfaces[0].methods[1].params[0].type_name(),
        "tuple<bool>"
    );
    for adapter in [
        hxn_gen::c_adapter(&library, "thing_core"),
        hxn_gen::hl_adapter(&library, "thing_core"),
    ] {
        assert!(adapter.contains("(String, i32,)"));
        assert!(adapter.contains("(input.bool()?,)"));
        assert!(adapter.contains("input.items(1)?"));
        assert!(adapter.contains("future_take_tuple_2_tuple_1_bool_int"));
        assert!(adapter.contains("future_take_tuple_2_bool_tuple_1_int"));
    }
    let files = classes(&library);
    let data = text_of(&files, "Data.hx");
    assert!(data.contains("pair:hxn.Tuple<String, Int>"));
    assert!(data.contains("flags:Array<hxn.Tuple<Bool>>"));
    let thing = text_of(&files, "Thing.hx");
    assert!(thing.contains("function one(value:hxn.Tuple<Bool>):hxn.Tuple<Bool>"));
    assert!(thing.contains("(hxn.Tuple<String, Int>) -> hxn.Tuple<Int, String>"));
    assert!(thing.contains("var p0 = input.readInt32(); var p1 = hxn.Wire.readText(input);"));
    for source in [
        "#[hxn::data] pub struct Bad { pub value: () }",
        "#[hxn::data] pub struct Bad { pub value: (Thing,) }",
    ] {
        let error = parse(
            "thing",
            &format!("#[hxn::interface] pub struct Thing; {source}"),
        )
        .unwrap_err();
        assert!(error.message.contains("a nonempty tuple"));
    }
}

#[test]
fn empty_records_consume_one_byte_inside_collections() {
    let library = parse(
        "thing",
        r#"
#[hxn::data] pub struct Empty {}
#[hxn::interface] pub struct Thing;
#[hxn::methods] impl Thing {
    pub fn values(values: Vec<Empty>) -> BTreeSet<Empty> { todo!() }
}
"#,
    )
    .unwrap();
    for adapter in [
        hxn_gen::c_adapter(&library, "thing_core"),
        hxn_gen::hl_adapter(&library, "thing_core"),
    ] {
        assert!(adapter.contains("if input.bool()? { return Err(Fault::Encoding); }"));
        assert!(adapter.contains("hxn_abi::wire::bool(out, false);"));
        assert!(adapter.contains("input.items(1)?"));
    }
    let files = classes(&library);
    let empty = &files
        .iter()
        .find(|file| file.path == "Empty.hx")
        .unwrap()
        .text;
    assert!(empty.contains("out.addByte(0);"));
    assert!(empty.contains("if (input.readByte() != 0)"));
}

#[test]
fn sets_cross_as_wrappers_with_rust_collection_semantics() {
    let library = parse(
        "thing",
        r#"
#[hxn::data]
pub enum Mode { Off, Quiet, Loud }
#[hxn::data]
pub struct Choices { pub selected: HashSet<Mode>, pub groups: Vec<BTreeSet<i32>> }
#[hxn::interface]
pub struct Thing;
#[hxn::methods]
impl Thing {
    pub fn echo(value: Choices) -> Choices { todo!() }
    pub fn unique(value: &HashSet<i32>) -> BTreeSet<i32> { todo!() }
    pub fn unordered() -> Future<HashSet<i32>> { todo!() }
    pub fn ordered() -> Future<BTreeSet<i32>> { todo!() }
    pub fn bytes(value: BTreeSet<u8>) -> HashSet<u8> { todo!() }
}
"#,
    )
    .unwrap();
    let methods = &library.interfaces[0].methods;
    assert_eq!(methods[1].params[0].type_name(), "set<i32>");
    assert_eq!(methods[1].returns_name(), "sorted_set<i32>");
    assert_eq!(methods[4].params[0].type_name(), "sorted_set<u8>");
    for adapter in [
        hxn_gen::c_adapter(&library, "thing_core"),
        hxn_gen::hl_adapter(&library, "thing_core"),
    ] {
        assert!(adapter.contains("std::collections::HashSet<Mode>"));
        assert!(adapter.contains("std::collections::BTreeSet<i32>"));
        assert!(adapter.contains("items.insert(input.i32()?)"));
        assert!(adapter.contains("hxn_thing_future_take_set_int"));
        assert!(adapter.contains("hxn_thing_future_take_sorted_set_int"));
    }
    let files = classes(&library);
    let choices = &files
        .iter()
        .find(|file| file.path == "Choices.hx")
        .unwrap()
        .text;
    assert!(choices.contains("selected:hxn.Set<Mode>"));
    assert!(choices.contains("groups:Array<hxn.Set<Int>>"));
    let thing = &files
        .iter()
        .find(|file| file.path == "Thing.hx")
        .unwrap()
        .text;
    assert!(thing.contains("function unique(value:hxn.Set<Int>):hxn.Set<Int>"));
    assert!(thing.contains("function unordered():hxn.Future<hxn.Set<Int>>"));
    assert!(thing.contains("function bytes(value:hxn.Set<Int>):hxn.Set<Int>"));
    let error = parse("thing", "#[hxn::interface] pub struct Thing; #[hxn::methods] impl Thing { pub fn invalid(value: HashSet<Thing>) {} }").unwrap_err();
    assert!(error.message.contains("a parameter is one of"));
}

#[test]
fn a_map_keeps_its_enum_key_type() {
    let source = r#"
#[hxn::data]
pub enum Mode { Quiet = -7, Loud = 9, Off = 42 }
#[hxn::data]
pub struct Table { pub counts: HashMap<Mode, i32>, pub nested: BTreeMap<Mode, Vec<String>> }
#[hxn::interface]
pub struct Thing;
#[hxn::methods]
impl Thing {
    pub fn echo(table: Table) -> Table { todo!() }
    pub fn totals(counts: &HashMap<Mode, i32>) -> BTreeMap<Mode, i32> { todo!() }
    pub fn later() -> Future<HashMap<Mode, i32>> { todo!() }
}
"#;
    let library = parse("thing", source).unwrap();
    assert!(
        matches!(&library.records[0].fields[0].ty, hxn_gen::Data::Map { key, .. } if **key == hxn_gen::Data::Enum(String::from("Mode")))
    );
    for adapter in [
        hxn_gen::c_adapter(&library, "thing_core"),
        hxn_gen::hl_adapter(&library, "thing_core"),
    ] {
        assert!(adapter.contains("std::collections::HashMap<Mode, i32>"));
        assert!(adapter.contains("std::collections::BTreeMap<Mode, Vec<String>>"));
        assert!(adapter.contains("read_mode(input.i32()?)?"));
        assert!(adapter.contains("write_mode(key)"));
    }
    let files = classes(&library);
    let table = &files
        .iter()
        .find(|file| file.path == "Table.hx")
        .unwrap()
        .text;
    assert!(table.contains("counts:Map<Mode, Int>"));
    assert!(table.contains("nested:Map<Mode, Array<String>>"));
    assert!(table.contains("new Map<Mode, Int>()"));
    let thing = &files
        .iter()
        .find(|file| file.path == "Thing.hx")
        .unwrap()
        .text;
    assert!(thing.contains("function totals(counts:Map<Mode, Int>):Map<Mode, Int>"));
    assert!(thing.contains("function later():hxn.Future<Map<Mode, Int>>"));
    assert!(hxn_gen::manifest(&library).contains("map<Mode, i32>"));
    let tagged = source.replace("Quiet = -7, Loud = 9, Off = 42", "Quiet(i32), Loud, Off");
    assert!(
        parse("thing", &tagged)
            .unwrap_err()
            .message
            .contains("a map keyed by")
    );
}

// A tagged enum is a Haxe enum with the same cases, serialized as the
// variant's index and then its fields. A box is its inner value, and a map
// is a Haxe `Map`.
#[test]
fn an_enum_whose_variants_hold_values_is_a_haxe_enum() {
    let source = r#"
use std::collections::{BTreeMap, HashMap};

#[hxn::data]
pub enum Kind { Plain, Fancy }

/// What happened.
#[hxn::data]
pub enum Event {
    Started,
    /// How far.
    Progress { done: u32, out: i32 },
    Moved(f64, Kind),
    Batch(Vec<Event>),
    Wrapped(Box<Event>),
    Counted(HashMap<String, i32>, BTreeMap<u8, Vec<Event>>),
}

#[hxn::interface]
pub struct Thing;

#[hxn::methods]
impl Thing {
    pub fn echo(event: Event) -> Event { todo!() }
    pub fn counts(of: &HashMap<String, i32>) -> BTreeMap<i32, String> { todo!() }
}
"#;
    let library = parse("thing", source).unwrap();
    assert_eq!(library.enums.len(), 1);
    let event = &library.tagged[0];
    let names: Vec<&str> = event.cases.iter().map(|case| case.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Started", "Progress", "Moved", "Batch", "Wrapped", "Counted"
        ]
    );
    assert!(event.cases[1].named && !event.cases[2].named);
    // Unnamed (tuple) fields are numbered when there is more than one.
    let fields = |case: usize| -> Vec<&str> {
        event.cases[case]
            .fields
            .iter()
            .map(|field| field.name.as_str())
            .collect()
    };
    assert_eq!(fields(2), ["value0", "value1"]);
    assert_eq!(fields(3), ["value"]);
    assert_eq!(
        event.cases[4].fields[0].ty,
        hxn_gen::Data::Boxed(Box::new(hxn_gen::Data::Tagged(String::from("Event"))))
    );
    let echo = &library.interfaces[0].methods[0];
    assert_eq!(
        (&echo.params[0].ty, &echo.returns),
        (&Type::Bytes, &Type::Bytes)
    );

    for adapter in [
        hxn_gen::c_adapter(&library, "thing"),
        hxn_gen::hl_adapter(&library, "thing"),
    ] {
        assert!(adapter.contains("use thing::{Thing, Kind, Event};"));
        // The variant's index, and an index past the last is rejected.
        assert!(adapter.contains("0 => Event::Started,"));
        assert!(adapter.contains("_ => return Err(Fault::Range),"));
        // A field is bound by its position, whatever its name.
        assert!(adapter.contains("Event::Progress { done: f0, out: f1 } => {"));
        assert!(adapter.contains("Event::Moved(f0, f1) => {"));
        // A recursive value is entered and left.
        assert!(adapter.contains("input.enter()?;") && adapter.contains("input.leave();"));
        assert!(adapter.contains("4 => Event::Wrapped(Box::new(hxn_read_event(input)?)),"));
        assert!(adapter.contains("let inner = &**f0; hxn_write_event(inner, out)?;"));
        assert!(adapter.contains(
            "let mut items: std::collections::HashMap<String, i32> = Default::default();"
        ));
        assert!(adapter.contains("std::collections::BTreeMap<u8, Vec<Event>>"));
    }

    let files = classes(&library);
    let event = text_of(&files, "Event.hx");
    assert!(event.contains("/** What happened. **/\nenum Event {\n\tStarted;\n"));
    assert!(event.contains("\t/** How far. **/\n\tProgress(done:UInt, out:Int);\n"));
    assert!(event.contains("\tMoved(value0:Float, value1:Kind);\n"));
    assert!(event.contains("\tWrapped(value:Event);\n"));
    assert!(event.contains("\tCounted(value0:Map<String, Int>, value1:Map<Int, Array<Event>>);\n"));
    // A Haxe enum cannot have methods, so a separate class serializes it.
    let wire = text_of(&files, "EventWire.hx");
    assert!(
        wire.contains("public static function write(value:Event, out:haxe.io.BytesBuffer):Void {")
    );
    assert!(wire.contains("\t\t\tcase Progress(var field0, var field1):\n\t\t\t\tout.addInt32(1);\n\t\t\t\tout.addInt32(field0);\n\t\t\t\tout.addInt32(field1);"));
    assert!(wire.contains("EventWire.write(field0, out);"));
    // Each field is read by a separate statement, in order.
    assert!(wire.contains(
        "\t\t\t\tvar value0:Float = input.readDouble();\n\t\t\t\tvar value1:Kind = (input.readInt32() : Kind);\n\t\t\t\treturn Event.Moved(value0, value1);"
    ));
    assert!(wire.contains("throw new haxe.Exception(\"not a case of Event\");"));
    assert!(wire.contains("out.addInt32(Lambda.count(field0));"));
    assert!(wire.contains("for (key0 => item0 in field0) {"));

    let manifest = hxn_gen::manifest(&library);
    assert!(manifest.contains("\"tagged\": ["));
    assert!(manifest.contains(
        "{ \"name\": \"Progress\", \"fields\": [{ \"name\": \"done\", \"type\": \"u32\" }, { \"name\": \"out\", \"type\": \"i32\" }] }"
    ));
    assert!(manifest.contains("\"type\": \"map<u8, list<Event>>\""));
}

// A function whose error type is one of the library's data types throws a
// typed exception holding the error. The value is passed alongside the
// message: the adapter creates a failure that carries it, and the binding
// fetches it after catching the message.
#[test]
fn a_failure_that_is_data_is_thrown_as_its_exception() {
    let source = r#"
#[hxn::data]
pub enum PantryError { Empty, Short { left: u32 } }

#[hxn::data]
pub enum Level { Low = 1, High }

#[hxn::data]
pub struct Refused { pub code: i32 }

#[hxn::interface]
pub struct Thing;

#[hxn::methods]
impl Thing {
    pub fn new() -> Result<Thing, Refused> { todo!() }
    pub fn take(&self, amount: u32) -> Result<i32, PantryError> { todo!() }
    pub fn level(&self) -> Result<(), Level> { todo!() }
    pub async fn later() -> Result<String, PantryError> { todo!() }
    pub fn plain(&self) -> Result<i32, String> { todo!() }
    pub fn each<E>(&self, f: impl Fn(i32) -> Result<i32, E>) -> Result<i32, E> { todo!() }
}
"#;
    let library = parse("thing", source).unwrap();
    let methods = &library.interfaces[0].methods;
    let errors: Vec<Option<String>> = methods
        .iter()
        .map(|method| method.error.as_ref().map(hxn_gen::Data::name))
        .collect();
    assert_eq!(
        errors,
        [
            Some(String::from("Refused")),
            Some(String::from("PantryError")),
            Some(String::from("Level")),
            Some(String::from("PantryError")),
            None,
            None
        ]
    );

    for adapter in [
        hxn_gen::c_adapter(&library, "thing"),
        hxn_gen::hl_adapter(&library, "thing"),
    ] {
        // The failure has the error's own message, with the error type's
        // index and then the error.
        assert!(
            adapter
                .contains("fn hxn_thrown_pantry_error(error: PantryError) -> hxn_abi::Failure {")
        );
        assert!(adapter.contains("hxn_abi::Failure::new(Status::ERROR, error.to_string());"));
        assert!(adapter.contains("hxn_abi::wire::i32(&mut value, 1);\n    match hxn_write_pantry_error(&error, &mut value) {"));
        assert!(adapter.contains("hxn_abi::wire::i32(&mut value, hxn_write_level(&error));"));
        assert!(adapter.contains("this.take(amount as u32).map_err(hxn_thrown_pantry_error)?"));
        // An async function's future is rejected with it.
        assert!(adapter.contains(
            "hxn_future::spawn(async move { Thing::later().await.map_err(hxn_thrown_pantry_error) })"
        ));
        assert!(adapter.contains("this.plain()?"));
        // The export the binding fetches the value with.
        assert!(adapter.contains("fn hxn_thing_thrown_take("));
        assert!(adapter.contains("hxn_abi::thrown::take()"));
    }
    assert!(
        hxn_gen::hl_adapter(&library, "thing")
            .contains("define_prim!(hlp_thing_thrown_take, hxn_thing_thrown_take, \"PRi_B\");")
    );
    assert!(hxn_gen::c_header(&library).contains("int32_t hxn_thing_thrown_take(hxn_buf *out);"));
    // The one bytes result that may be none.
    assert!(
        text_of(&classes(&library), "HxnThingNative.hx")
            .contains("static function thrown_take():Null<haxe.io.Bytes>;")
    );
    assert!(hxn_gen::cpp_glue(&library).contains("inline Array<unsigned char> thrown_take() {"));

    let files = classes(&library);
    // The exception is named after the error, without a trailing `Error`.
    let exception = text_of(&files, "PantryException.hx");
    assert!(exception.contains(
        "class PantryException extends haxe.Exception {\n\tpublic final error:PantryError;"
    ));
    assert!(text_of(&files, "RefusedException.hx").contains("public final error:Refused;"));
    assert!(text_of(&files, "LevelException.hx").contains("public final error:Level;"));
    let thrown = text_of(&files, "HxnThingThrown.hx");
    assert!(thrown.contains("public static function typed(error:haxe.Exception):haxe.Exception {"));
    assert!(thrown.contains(
        "\t\t\tcase 1:\n\t\t\t\tvar value:PantryError = PantryErrorWire.read(input);\n\t\t\t\treturn new PantryException(error.message, value, error);"
    ));
    assert!(thrown.contains("var value:Level = (input.readInt32() : Level);"));
    // A function whose error type is data catches the exception the
    // message was thrown as; a function with any other error does not.
    let thing = text_of(&files, "Thing.hx");
    assert!(thing.contains("\tpublic function take(amount:UInt):Int {\n\t\ttry {\n\t\t\treturn "));
    assert!(thing.contains(
        "\t\t} catch (error:haxe.Exception) {\n\t\t\tthrow HxnThingThrown.typed(error);\n\t\t}\n\t}"
    ));
    assert_eq!(thing.matches("HxnThingThrown.typed(error)").count(), 3);
    // A future's failure is converted to a typed exception when its value
    // is taken.
    let future = text_of(&files, "HxnThingFuture.hx");
    assert!(future.contains("catch (error:haxe.Exception) throw HxnThingThrown.typed(error)"));
    // The exception classes and the class that builds them, which a CPPIA
    // script takes from its host like the rest.
    let files = classes(&library);
    assert!(files.iter().any(|file| file.path == "PantryException.hx"));
    assert!(files.iter().any(|file| file.path == "HxnThingThrown.hx"));

    let manifest = hxn_gen::manifest(&library);
    assert!(manifest.contains("\"throws\": \"PantryError\","));
    assert_eq!(manifest.matches("\"throws\"").count(), 4);

    // A library with no such error type generates none of this.
    let plain = parse(
        "thing",
        "#[hxn::interface]\npub struct Thing;\n#[hxn::methods]\nimpl Thing {\n    pub fn plain(&self) -> Result<i32, String> { todo!() }\n}\n",
    )
    .unwrap();
    assert!(!hxn_gen::c_adapter(&plain, "thing").contains("thrown"));
    assert!(
        !classes(&plain)
            .iter()
            .any(|file| file.path.contains("Thrown"))
    );

    // The library is responsible for keeping the exception's name free.
    let clash = parse(
        "thing",
        "#[hxn::data]\npub enum PantryError { Empty }\n#[hxn::data]\npub struct PantryException { pub x: i32 }\n#[hxn::interface]\npub struct Thing;\n#[hxn::methods]\nimpl Thing {\n    pub fn take(&self) -> Result<i32, PantryError> { todo!() }\n}\n",
    )
    .unwrap_err();
    assert!(
        clash.message.contains(
            "`PantryException` is the exception a failure with `PantryError` is thrown as"
        ),
        "{}",
        clash.message
    );
}

// A future, a stream and a signal carry data in its wire format, and a
// callback's data parameters and return value use the same format: the
// adapter serializes on the library's side, and the binding on Haxe's.
#[test]
fn data_is_carried_over_time_and_by_lent_functions() {
    let source = r#"
#[hxn::data]
pub enum Mode { Quiet, Loud }

#[hxn::data]
pub struct Point { pub x: f64 }

#[hxn::interface]
pub struct Thing;

#[hxn::methods]
impl Thing {
    pub fn place() -> Future<Point> { todo!() }
    pub fn modes() -> Stream<Vec<Mode>> { todo!() }
    pub fn mode() -> Signal<Mode> { todo!() }
    pub fn small() -> Future<u8> { todo!() }
    pub async fn maybe() -> Option<i32> { todo!() }
    pub fn each<E>(points: &[Point], f: impl Fn(&Point, Mode) -> Result<Mode, E>) -> Result<(), E> { todo!() }
    pub fn pick<E>(f: impl Fn(Vec<Point>) -> Result<Option<Point>, E>) -> Result<(), E> { todo!() }
    pub fn bytes<E>(f: impl Fn(i32) -> Result<Vec<u8>, E>) -> Result<Vec<u8>, E> { todo!() }
}
"#;
    let library = parse("thing", source).unwrap();
    let methods = &library.interfaces[0].methods;
    let point = hxn_gen::Data::Record(String::from("Point"));
    let mode = hxn_gen::Data::Enum(String::from("Mode"));
    assert_eq!(
        methods[0].returns,
        Type::Future(Box::new(Type::Data(point.clone())))
    );
    assert_eq!(
        methods[4].returns,
        Type::Future(Box::new(Type::Data(hxn_gen::Data::Option(Box::new(
            hxn_gen::Data::I32
        )))))
    );
    assert_eq!(
        methods[5].params[1].ty,
        Type::Lent {
            params: vec![Type::Data(point.clone()), Type::Data(mode.clone())],
            returns: Box::new(Type::Data(mode)),
        }
    );

    let c = hxn_gen::c_adapter(&library, "thing");
    let hl = hxn_gen::hl_adapter(&library, "thing");
    for adapter in [&c, &hl] {
        // The value taken is the library's type, serialized to its wire
        // format.
        assert!(adapter.contains("this.take::<Point>()?"));
        assert!(adapter.contains("this.next::<Vec<Mode>>()?"));
        assert!(adapter.contains("hxn_write_mode(&this.get::<Mode>()?)"));
        assert!(adapter.contains("i32::from(this.take::<u8>()?)"));
        assert!(adapter.contains("this.take::<Option<i32>>()?"));
        // A callback's data arguments are serialized before the call, whether
        // the library passes them by value or by reference, and its return
        // value is deserialized after.
        assert!(adapter.contains("std::borrow::Borrow::<Point>::borrow(&a0)"));
        assert!(
            adapter.contains("let a1 = hxn_write_mode(std::borrow::Borrow::<Mode>::borrow(&a1));")
        );
        assert!(adapter.contains(
            "call_yi_to_i(&f, &a0, a1)?; Ok::<_, hxn_abi::Failure>(hxn_read_mode(out)?)"
        ));
        assert!(adapter.contains("std::borrow::Borrow::<[Point]>::borrow(&a0)"));
        assert!(adapter.contains("unsafe fn call_i_to_y("));
    }
    assert!(c.contains("pub unsafe extern \"C\" fn hxn_thing_future_take_point(this: RawHandle, out: *mut Buf, err: *mut Buf)"));
    assert!(c.contains("pub unsafe extern \"C\" fn hxn_thing_signal_get_mode(this: RawHandle, out: *mut i32, err: *mut Buf)"));
    assert!(hl.contains(
        "define_prim!(hlp_thing_future_take_point, hxn_thing_future_take_point, \"PXhxn_handle_Ri_B\");"
    ));
    assert!(hl.contains("define_prim!(hlp_thing_stream_next_list_mode, hxn_thing_stream_next_list_mode, \"PXhxn_handle_Ri_B\");"));
    // Bytes a callback returns are a `haxe.io.Bytes`, read directly.
    assert!(hl.contains("\"PPi_OiB_Ri_B\""));
    assert!(hl.contains("hxn_hl::buffer(hxn_hl::call(env.cast(), &mut args).cast())"));
    assert!(
        hxn_gen::cpp_glue(&library).contains("hxn::give_bytes((Array<unsigned char>)result, out)")
    );

    let files = classes(&library);
    let future = text_of(&files, "HxnThingFuture.hx");
    assert!(future.contains("public static function ofPoint(hxnRaw:hxn.Handle):hxn.Future<Point>"));
    assert!(
        future.contains(
            "var input = new haxe.io.BytesInput(HxnThingNative.future_take_point(hxnRaw));"
        )
    );
    assert!(future.contains("Point.hxnRead(input);"));
    assert!(future.contains("public static function ofU8(hxnRaw:hxn.Handle):hxn.Future<Int>"));
    assert!(
        future.contains(
            "public static function ofOptionInt(hxnRaw:hxn.Handle):hxn.Future<Null<Int>>"
        )
    );
    let signal = text_of(&files, "HxnThingSignal.hx");
    assert!(signal.contains("(HxnThingNative.signal_get_mode(hxnRaw) : Mode)"));
    let thing = text_of(&files, "Thing.hx");
    assert!(thing.contains(
        "public static function each(points:Array<Point>, f:(Point, Mode) -> Mode):Void"
    ));
    assert!(thing.contains("var fGuarded = function(a0:haxe.io.Bytes, a1:Int):Null<Int> {"));
    assert!(thing.contains("var d0:Point = {"));
    assert!(thing.contains("public static function bytes(f:(Int) -> haxe.io.Bytes):haxe.io.Bytes"));
    // Bytes a lent function returns are given as `haxe.io.Bytes`; hxn.Native
    // gives hxcpp's glue their data.
    assert!(thing.contains("return out.getBytes();"));

    let manifest = hxn_gen::manifest(&library);
    assert!(manifest.contains("\"returns\": \"future<Point>\""));
    assert!(manifest.contains("\"returns\": \"stream<list<Mode>>\""));
    assert!(manifest.contains("\"type\": \"fn(Point, Mode) -> Mode\""));

    // Two carried types whose take calls would have the same name are
    // rejected.
    let clash = parse(
        "thing",
        "#[hxn::data]\npub struct Point { pub x: f64 }\n#[hxn::data]\npub struct ListPoint { pub x: f64 }\n#[hxn::interface]\npub struct Thing;\n#[hxn::methods]\nimpl Thing {\n    pub fn one() -> Future<Vec<Point>> { todo!() }\n    pub fn other() -> Future<ListPoint> { todo!() }\n}\n",
    )
    .unwrap_err();
    assert!(
        clash
            .message
            .contains("would be taken by calls of one name"),
        "{}",
        clash.message
    );
}

#[test]
fn a_declared_package_holds_every_class() {
    let source = "hxn::package!(\"sound.devices\");\n\n#[hxn::data]\npub enum Mode { Quiet, Loud }\n\n#[hxn::interface]\npub struct Player;\n\n#[hxn::methods]\nimpl Player {\n    pub fn new(mode: Mode) -> Self { Player }\n}\n";
    let library = parse("sound", source).unwrap();
    assert_eq!(library.package.as_deref(), Some("sound.devices"));
    let files = classes(&library);
    assert!(!files.is_empty());
    for file in files {
        assert!(file.path.starts_with("sound/devices/"), "{}", file.path);
        let first = file
            .text
            .lines()
            .find(|line| !line.starts_with("//") && !line.is_empty());
        assert_eq!(first, Some("package sound.devices;"), "{}", file.path);
    }
    assert!(hxn_gen::manifest(&library).contains("\"package\": \"sound.devices\""));
    // Without one, the classes are in the top-level package.
    let top = parse(
        "sound",
        &source.replace("hxn::package!(\"sound.devices\");", ""),
    )
    .unwrap();
    assert!(top.package.is_none() && !hxn_gen::manifest(&top).contains("\"package\""));
    assert!(classes(&top).iter().all(|file| !file.path.contains('/')));
    // A package inside hxn's, but not inside one of hxn's own.
    let inside = parse(
        "sound",
        &source.replace(
            "hxn::package!(\"sound.devices\");",
            "hxn::package!(\"hxn.sound\");",
        ),
    )
    .unwrap();
    assert!(
        classes(&inside)
            .iter()
            .all(|file| file.path.starts_with("hxn/sound/"))
    );

    for (declared, why) in [
        ("hxn::package!(\"Sound\");", "not a Haxe package name"),
        ("hxn::package!(\"hxn\");", "not a Haxe package name"),
        ("hxn::package!(\"hxn.native\");", "not a Haxe package name"),
        (
            "hxn::package!(\"hxn.reactive.sound\");",
            "not a Haxe package name",
        ),
        (
            "hxn::package!(sound);",
            "takes the package's name as a string",
        ),
        (
            "hxn::package!(\"a\");\nhxn::package!(\"b\");",
            "declared twice",
        ),
    ] {
        let error = parse(
            "sound",
            &format!("{declared}\n{source}").replace("hxn::package!(\"sound.devices\");", ""),
        )
        .unwrap_err();
        assert!(error.message.contains(why), "{declared}: {}", error.message);
    }
}

#[test]
fn a_file_the_build_script_writes_is_read_from_out_dir() {
    let dir = std::env::temp_dir().join(format!("hxn-out-dir-{}", std::process::id()));
    let out = dir.join("out");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(
        dir.join("src/lib.rs"),
        "hxn::package!(\"window\");\n\ninclude!(concat!(env!(\"OUT_DIR\"), \"/window.rs\"));\n\n// Other includes are not the API: one of bytes, and one inside a module.\nconst TABLE: &[u8] = include_bytes!(\"lib.rs\");\nmod backend {\n    include!(concat!(env!(\"OUT_DIR\"), \"/missing/native.rs\"));\n}\n",
    )
    .unwrap();
    std::fs::write(
        out.join("window.rs"),
        "#[hxn::interface]\npub struct Window;\n\n#[hxn::methods]\nimpl Window {\n    pub fn valid(&self) -> bool { true }\n}\n",
    )
    .unwrap();

    let mut asked = 0;
    let (library, files) =
        hxn_gen::parse_crate_with("window", &dir.join("src/lib.rs"), &mut || {
            asked += 1;
            Ok(out.clone())
        })
        .unwrap();
    assert_eq!(asked, 1);
    assert_eq!(library.interfaces[0].name, "Window");
    assert_eq!(library.package.as_deref(), Some("window"));
    assert_eq!(files.last().unwrap(), &out.join("window.rs"));

    // Without a way to find OUT_DIR, the include is an error that names it.
    let error = hxn_gen::parse_crate("window", &dir.join("src/lib.rs")).unwrap_err();
    assert_eq!(error.line, 3);
    assert!(
        error
            .message
            .contains("`window.rs` is included from the build script's OUT_DIR")
    );

    // A library with no such include never asks.
    std::fs::write(
        dir.join("src/lib.rs"),
        "#[hxn::interface]\npub struct Window;\n",
    )
    .unwrap();
    hxn_gen::parse_crate_with("window", &dir.join("src/lib.rs"), &mut || {
        panic!("asked for OUT_DIR")
    })
    .unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_close_of_the_librarys_own_replaces_hxns() {
    let source = "#[hxn::interface]\npub struct Window;\n\n#[hxn::methods]\nimpl Window {\n    pub fn new() -> Self { Window }\n    /// Closes the window.\n    pub fn close(&self) {}\n    pub fn raw(&self, which: i32) -> i64 { 0 }\n}\n";
    let library = parse("xwindow", source).unwrap();
    let files = classes(&library);
    let window = &files[0].text;
    assert_eq!(
        window.matches("public function close()").count(),
        1,
        "{window}"
    );
    assert!(window.contains("/** Closes the window. **/"));
    assert!(window.contains("public function raw(which:Int):haxe.Int64"));
    // The release has a name of its own, apart from the library's `close`.
    for adapter in [
        hxn_gen::hl_adapter(&library, "xwindow"),
        hxn_gen::c_adapter(&library, "xwindow"),
    ] {
        assert!(adapter.contains("fn hxn_xwindow_window_drop("));
        assert!(adapter.contains("fn hxn_xwindow_window_close("));
    }
    let error = parse("xwindow", &source.replace("fn raw(", "fn drop(")).unwrap_err();
    assert!(
        error.message.contains("`drop` names the export"),
        "{}",
        error.message
    );
}

#[test]
fn a_parameter_named_like_a_keyword_is_renamed_where_it_is_one() {
    let source = "#[hxn::interface]\npub struct Window;\n\n#[hxn::methods]\nimpl Window {\n    pub fn new() -> Self { Window }\n    pub fn set(&self, protected: bool, delete: i32, default: f64) {}\n}\n";
    let library = parse("xwindow", source).unwrap();
    let header = hxn_gen::c_header(&library);
    assert!(
        header.contains("int32_t protected_, int32_t delete_, double default_"),
        "{header}"
    );
    let glue = hxn_gen::cpp_glue(&library);
    assert!(
        glue.contains("bool protected_, int delete_, double default_)"),
        "{glue}"
    );
    let files = classes(&library);
    let window = &files[0].text;
    assert!(
        window.contains("public function set(protected:Bool, delete:Int, default_:Float):Void"),
        "{window}"
    );
}

#[test]
fn a_slice_of_numbers_is_a_typed_buffer_lent_for_the_call() {
    let source = "#[hxn::interface]\npub struct Physics;\n\n#[hxn::methods]\nimpl Physics {\n    pub fn step(positions: &mut [f32], masses: &[f64], indices: &[u16]) {}\n    pub async fn later(values: &[i32]) -> i32 { 0 }\n}\n";
    let library = parse("physics", source).unwrap();
    let step = &library.interfaces[0].methods[0];
    assert_eq!(step.params[0].ty, Type::BytesMut);
    assert!(step.params.iter().all(|param| param.data.is_none()));

    let c = hxn_gen::c_adapter(&library, "physics_core");
    assert!(c.contains("positions: SliceMut<'_>"));
    assert!(c.contains(
        "let mut positions = hxn_abi::ElementsMut::<f32>::new(positions.into_bytes()?)?;"
    ));
    assert!(c.contains("let masses = hxn_abi::Elements::<f64>::new(masses.as_bytes()?)?;"));
    assert!(c.contains("hxn_abi::apart(positions.addresses(), masses.addresses())?;"));
    assert!(c.contains("Physics::step(&mut positions, &masses, &indices)"));
    assert!(c.contains("let values = <[i32]>::to_vec(&values);"));

    let hl = hxn_gen::hl_adapter(&library, "physics_core");
    assert!(hl.contains("indices: *mut vbyte)"));
    assert!(hl.contains(
        "let indices = hxn_abi::Elements::<u16>::new(hxn_hl::elements(indices, 2)?.as_bytes()?)?;"
    ));
    assert!(hl.contains(
        "hxn_abi::apart(hxn_hl::elements_mut(positions, 4)?.addresses(), hxn_hl::elements(masses, 8)?.addresses())?;"
    ));

    let physics = &classes(&library)[0].text;
    assert!(physics.contains(
        "public static function step(positions:hxn.Float32Buffer, masses:hxn.Float64Buffer, indices:hxn.UInt16Buffer):Void"
    ));
    assert!(physics.contains("physics_step(positions, masses, indices)"));
    let natives = classes(&library);
    let native = natives
        .iter()
        .find(|file| file.path.ends_with("Native.hx"))
        .expect("a native class");
    assert!(native.text.contains(
        "physics_step(positions:hxn.Float32Buffer, masses:hxn.Float64Buffer, indices:hxn.UInt16Buffer):Void"
    ));
    let glue = hxn_gen::cpp_glue(&library);
    assert!(glue.contains("Array<float> positions"));
    assert!(glue.contains("Array<unsigned char> indices"));

    let manifest = hxn_gen::manifest(&library);
    assert!(manifest.contains("{ \"name\": \"positions\", \"type\": \"buffer_mut<f32>\" }"));
    assert!(manifest.contains("{ \"name\": \"values\", \"type\": \"buffer<i32>\" }"));

    let (_, message) = refused("pub async fn later(values: &mut [f32]) {}");
    assert!(message.contains("a buffer to write into"), "{message}");
}

fn rayzor(source: &str) -> (Library, String, Vec<File>) {
    let library = parse("tokens", source).unwrap();
    assert_eq!(hxn_gen::rayzor_unsupported(&library), None);
    let adapter = hxn_gen::rayzor_adapter(&library, "tokens_core");
    let classes = hxn_gen::rayzor_classes(&library);
    (library, adapter, classes)
}

#[test]
fn rayzor_classes_state_who_owns_each_object() {
    let (_, adapter, classes) = rayzor(
        "#[hxn::interface]\npub struct Token;\n\n#[hxn::methods]\nimpl Token {\n    pub fn new(id: u8) -> Self { todo!() }\n    pub fn see(&self, other: &Token, extra: Option<&mut Token>) {}\n    pub fn eat(&mut self, other: Token) {}\n    pub fn half(&self) -> Option<Token> { None }\n    pub fn finish(self) -> i32 { 0 }\n}\n",
    );
    let token = &classes[0].text;
    for line in [
        "@:derive(Drop)\n@:move\nclass Token {",
        "public function drop():Void\n\t\tHxnTokensNative.token_drop(hxnTake());",
        "public function see(@:borrow other:Token, @:borrow extra:Null<Token>):Void",
        "public function eat(@:owned other:Token):Void",
        "@:consume public function finish():Int",
        "@:consume public function close():Void",
        "HxnTokensNative.token_eat(hxnRaw, Token.hxnTaken(other))",
        "HxnTokensNative.token_finish(hxnTake())",
    ] {
        assert!(token.contains(line), "{line}\n{token}");
    }
    // A value taken out of its handle frees the handle too.
    assert!(adapter.contains("let this = hxn_rayzor::take::<Token>(this)?;"));
    assert!(adapter.contains("let other = hxn_rayzor::take::<Token>(other)?;"));
    assert!(adapter.contains("drop(hxn_rayzor::take::<Token>(this)?);"));
    assert!(
        adapter.contains("u8::try_from(id as i32).map_err(|_| Fault::Range)?"),
        "{adapter}"
    );
}

#[test]
fn rayzor_lists_each_export_with_its_kinds() {
    let (_, adapter, classes) = rayzor(
        "#[hxn::function]\npub fn echo(text: &str, loud: bool, by: f64, at: i64) -> String { todo!() }\n",
    );
    let symbol = "hxn_tokens_tokens_echo";
    assert!(
        adapter.contains(&format!(
            "Method::new(\"hxn_tokens::Exports\", \"tokens_echo\", \"{symbol}\", &[Kind::Ptr, Kind::Bool, Kind::F64, Kind::I64], Kind::Ptr)"
        )),
        "{adapter}"
    );
    assert!(adapter.contains(&format!("Symbol::new(\"{symbol}\", {symbol} as *const _)")));
    let externs = classes
        .iter()
        .find(|file| file.path == "HxnTokensNativeExports.hx")
        .expect("the extern class");
    assert!(externs.text.contains(&format!(
        "@:native(\"{symbol}\") static function tokens_echo(text:String, loud:Bool, by:Float, at:haxe.Int64):String;"
    )));
}

#[test]
fn rayzor_passes_bytes_and_data() {
    let (_, adapter, classes) = rayzor(
        "#[hxn::data]\npub enum Kind {\n    A,\n    B,\n}\n\n#[hxn::data]\npub struct Entry {\n    pub name: String,\n}\n\n#[hxn::function]\npub fn mix(from: &[u8], into: &mut [u8]) -> Vec<u8> { todo!() }\n\n#[hxn::function]\npub fn file(entry: &Entry, kind: Kind) -> Result<Kind, Entry> { todo!() }\n",
    );
    // Checked before either argument is a reference.
    let checked = adapter.find(
        "apart(hxn_rayzor::slice(into)?.addresses(), hxn_rayzor::slice(from)?.addresses())?;",
    );
    let opened = adapter.find("hxn_rayzor::slice_mut(into)?.into_bytes()?");
    assert!(checked.is_some() && checked < opened, "{adapter}");
    assert!(
        adapter.contains("hxn_rayzor::slice(entry)?.as_bytes()?"),
        "{adapter}"
    );
    assert!(adapter.contains("let kind = kind as i32;"), "{adapter}");
    assert!(adapter.contains("fn hxn_tokens_thrown"), "{adapter}");
    let text = |path: &str| {
        &classes
            .iter()
            .find(|file| file.path == path)
            .unwrap_or_else(|| panic!("no {path}"))
            .text
    };
    let namespace = text("Tokens.hx");
    assert!(
        namespace.contains(
            "public static function mix(from:haxe.io.Bytes, into:haxe.io.Bytes):haxe.io.Bytes"
        ),
        "{namespace}"
    );
    assert!(
        namespace.contains("HxnTokensNative.tokens_file(entryBytes, kind)"),
        "{namespace}"
    );
    assert!(namespace.contains(".typed(error);"), "{namespace}");
    assert!(
        text("HxnTokensNative.hx")
            .contains("public static function thrown_take():Null<haxe.io.Bytes>")
    );
    text("EntryException.hx");
}

#[test]
fn rayzor_views_a_buffer_in_the_bytes_object() {
    let (_, adapter, classes) =
        rayzor("#[hxn::function]\npub fn add(from: &[i16], into: &mut [f64]) {}\n");
    for expected in [
        "apart(hxn_rayzor::slice(into)?.addresses(), hxn_rayzor::slice(from)?.addresses())?;",
        "let from = hxn_abi::Elements::<i16>::new(hxn_rayzor::slice(from)?.as_bytes()?)?;",
        "let mut into = hxn_abi::ElementsMut::<f64>::new(hxn_rayzor::slice_mut(into)?.into_bytes()?)?;",
    ] {
        assert!(adapter.contains(expected), "{adapter}");
    }
    let namespace = classes.iter().find(|f| f.path == "Tokens.hx").unwrap();
    for expected in [
        "add(from:hxn.Int16Buffer, into:hxn.Float64Buffer):Void",
        "tokens_add(from.hxnData(), into.hxnData())",
    ] {
        assert!(namespace.text.contains(expected), "{}", namespace.text);
    }
}

#[test]
fn rayzor_lends_a_cell_by_its_address() {
    let (_, adapter, classes) =
        rayzor("#[hxn::function]\npub fn work(done: &AtomicI32, stop: &AtomicFlag) {}\n");
    for expected in [
        "fn hxn_tokens_tokens_work(done: *mut i32, stop: *mut i32)",
        "AtomicFlag::from_ptr(stop)",
        "&[Kind::Ptr, Kind::Ptr], Kind::Void",
    ] {
        assert!(adapter.contains(expected), "{adapter}");
    }
    let namespace = classes.iter().find(|f| f.path == "Tokens.hx").unwrap();
    assert!(
        namespace
            .text
            .contains("tokens_work(hxn.AtomicInt.hxnLent(done), hxn.AtomicBool.hxnLent(stop))"),
        "{}",
        namespace.text
    );
}

#[test]
fn rayzor_refuses_a_type_it_does_not_bind_by_name() {
    for (source, refused) in [
        (
            "#[hxn::interface(shared)]\npub struct Tally;\n",
            "`Tally` is a shared interface",
        ),
        (
            "#[hxn::interface]\npub struct Image;\n\n#[hxn::methods]\nimpl Image {\n    pub fn load<E>(&mut self, done: impl Fn(i32) -> Result<(), E>) -> Result<(), E> { todo!() }\n}\n",
            "`Image::load` has a parameter, `done`,",
        ),
        (
            "#[hxn::function]\npub async fn wait() {}\n",
            "has a result of a type",
        ),
    ] {
        let library = parse("tokens", source).unwrap();
        let message = hxn_gen::rayzor_unsupported(&library).expect("refused");
        assert!(message.contains(refused), "{message}");
        assert!(
            message.ends_with("hxn does not bind for Rayzor"),
            "{message}"
        );
    }
}

#[test]
fn a_parameter_can_have_the_name_of_anything_in_an_adapter() {
    let source = "#[hxn::interface]\npub struct Named;\n\n#[hxn::methods]\nimpl Named {\n    pub fn reversed(bytes: &[u8]) -> Vec<u8> { Vec::new() }\n    pub fn joined(string: &str, utf16: &str) -> String { String::new() }\n    pub fn add_into(apart: &mut [u8], slice: &[u8], guard: i32) {}\n    pub fn cut(data: &[u8], data_length: i32) {}\n    pub fn listed(stream: i32, sender: i32) -> Vec<Thing> { Vec::new() }\n}\n\n#[hxn::interface]\npub struct Thing;\n\n#[hxn::methods]\nimpl Thing {}\n";
    let library = parse("named", source).unwrap();
    let c = hxn_gen::c_adapter(&library, "named_core");
    let hl = hxn_gen::hl_adapter(&library, "named_core");
    assert!(hl.contains("hxn_hl::bytes(&data)"), "{hl}");
    assert!(hl.contains("let string = hxn_hl::string(string)?"), "{hl}");
    assert!(
        hl.contains("data: *mut vbyte, hxn_data_length: i32, data_length: i32"),
        "{hl}"
    );
    for adapter in [&c, &hl] {
        assert!(adapter.contains("hxn_abi::apart("), "{adapter}");
        // The names bound for a list come after the call that uses them.
        let call = adapter.find("Named::listed(stream, sender)").unwrap();
        assert!(call < adapter.find("let (sender, stream)").unwrap());
        // Only types and macros are imported, so that every function is
        // called by its path.
        for line in adapter
            .lines()
            .filter(|line| line.starts_with("use hxn_abi::") || line.starts_with("use hxn_hl::"))
        {
            for name in [
                "apart", "bytes", "guard", "handle", "manage", "prim", "slice", "string",
            ] {
                assert!(!line.contains(&format!(" {name},")), "{line}");
            }
        }
    }
}

#[test]
fn the_open_objects_of_each_class_are_counted_by_position() {
    let source = "#[hxn::interface(shared)]\npub struct Font;\n\n#[hxn::methods]\nimpl Font {\n    pub fn load() -> Self { todo!() }\n}\n\n#[hxn::interface]\npub struct Window;\n\n#[hxn::methods]\nimpl Window {\n    pub fn new() -> Self { todo!() }\n    pub fn close(&mut self) { todo!() }\n}\n\n#[hxn::interface]\npub struct Engine;\n\n#[hxn::methods]\nimpl Engine {\n    pub fn new() -> Self { todo!() }\n}\n";
    let library = parse("text", source).unwrap();
    let c = hxn_gen::c_adapter(&library, "text_core");
    let hl = hxn_gen::hl_adapter(&library, "text_core");
    for adapter in [&c, &hl] {
        assert!(adapter.contains("0 => hxn_abi::open::unclosed::<Arc<Font>>(),"));
        assert!(adapter.contains("1 => hxn_abi::open::unclosed::<Weak<Font>>(),"));
        // `Window` has a `close` of its own, which does not release the handle.
        assert!(adapter.contains("2 => hxn_abi::open::unclosed::<Engine>(),"));
        assert!(!adapter.contains("unclosed::<Window>"));
        assert!(adapter.contains("pub extern \"C\" fn hxn_text_handles_open(index: i32) -> i32"));
    }
    assert!(hl.contains("define_prim!(hlp_text_handles_track, hxn_text_handles_track, \"P_v\");"));
    assert!(hl.contains("define_prim!(hlp_text_handles_open, hxn_text_handles_open, \"Pi_i\");"));
    let header = hxn_gen::c_header(&library);
    assert!(header.contains("void hxn_text_handles_track(void);"));
    assert!(header.contains("int32_t hxn_text_handles_open(int32_t index);"));
    let files = classes(&library);
    let memory = files
        .iter()
        .find(|file| file.path == "HxnTextMemory.hx")
        .unwrap();
    assert!(
        memory
            .text
            .contains("hxn.Handles.watch(\"text\", [\"Font\", \"FontWeak\", \"Engine\"], "),
        "{}",
        memory.text
    );
}

#[test]
fn rayzor_drops_an_object_with_a_close_of_its_own() {
    let (_, adapter, classes) = rayzor(
        "#[hxn::interface]\npub struct Window;\n\n#[hxn::methods]\nimpl Window {\n    pub fn new() -> Self { todo!() }\n    pub fn close(&self) {}\n}\n",
    );
    let window = &classes[0].text;
    // The library's `close` borrows the object, as on the other runtimes.
    assert!(
        window
            .contains("\tpublic function close():Void\n\t\tHxnTokensNative.window_close(hxnRaw);")
    );
    assert_eq!(window.matches("function close(").count(), 1);
    assert!(window.contains("HxnTokensNative.window_drop(hxnTake());"));
    assert!(adapter.contains("drop(hxn_rayzor::take::<Window>(this)?);"));
}

#[test]
fn rayzor_counts_its_open_objects() {
    let (_, adapter, classes) = rayzor(
        "#[hxn::interface]\npub struct Token;\n\n#[hxn::methods]\nimpl Token {\n    pub fn new() -> Self { todo!() }\n}\n",
    );
    assert!(adapter.contains("0 => hxn_abi::open::unclosed::<Token>(),"));
    assert!(adapter.contains(
        "Method::new(\"hxn_tokens::Exports\", \"handles_open\", \"hxn_tokens_handles_open\", &[Kind::I64], Kind::I64)"
    ));
    let native = classes
        .iter()
        .find(|file| file.path == "HxnTokensNative.hx")
        .unwrap();
    assert!(native.text.contains(
        "@:keep static final handles = hxn.Handles.watch(\"tokens\", [\"Token\"], () -> HxnTokensNativeExports.handles_track(), index -> HxnTokensNativeExports.handles_open(index));"
    ));
}
