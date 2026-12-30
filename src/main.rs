//! Etapa 09: wl_compositor version 1 y ciclo básico de recursos.
//! Sin DRM, Pixman, wl_shm, xdg-shell ni imagen visible todavía.
//! Accedemos a libwayland-server directamente por FFI desde Rust.

use std::error::Error;
use std::ffi::{c_char, c_int, c_void, CStr};
use std::io;
use std::ptr::{self, NonNull};

#[repr(C)]
struct WlDisplay { _private: [u8; 0] }
#[repr(C)]
struct WlEventLoop { _private: [u8; 0] }
#[repr(C)]
struct WlEventSource { _private: [u8; 0] }
#[repr(C)]
struct WlClient { _private: [u8; 0] }
#[repr(C)]
struct WlResource { _private: [u8; 0] }
#[repr(C)]
struct WlGlobal { _private: [u8; 0] }
#[repr(C)]
struct WlInterface { _private: [u8; 0] }

type BindFn = unsafe extern "C" fn(*mut WlClient, *mut c_void, u32, u32);
type DestroyFn = unsafe extern "C" fn(*mut WlResource);

#[link(name = "wayland-server")]
unsafe extern "C" {
    static wl_compositor_interface: WlInterface;
    static wl_surface_interface: WlInterface;
    static wl_region_interface: WlInterface;
    static wl_callback_interface: WlInterface;
    fn wl_display_create() -> *mut WlDisplay;
    fn wl_display_destroy(display: *mut WlDisplay);
    fn wl_display_destroy_clients(display: *mut WlDisplay);
    fn wl_display_add_socket_auto(display: *mut WlDisplay) -> *const c_char;
    fn wl_display_get_event_loop(display: *mut WlDisplay) -> *mut WlEventLoop;
    fn wl_display_run(display: *mut WlDisplay);
    fn wl_display_terminate(display: *mut WlDisplay);
    fn wl_event_loop_add_signal(
        loop_ptr: *mut WlEventLoop, signal: c_int,
        callback: Option<unsafe extern "C" fn(c_int, *mut c_void) -> c_int>,
        data: *mut c_void,
    ) -> *mut WlEventSource;
    fn wl_global_create(
        display: *mut WlDisplay, interface: *const WlInterface, version: c_int,
        data: *mut c_void, bind: Option<BindFn>,
    ) -> *mut WlGlobal;
    fn wl_resource_create(
        client: *mut WlClient, interface: *const WlInterface,
        version: c_int, id: u32,
    ) -> *mut WlResource;
    fn wl_resource_set_implementation(
        resource: *mut WlResource, implementation: *const c_void,
        data: *mut c_void, destructor: Option<DestroyFn>,
    );
    fn wl_resource_get_user_data(resource: *mut WlResource) -> *mut c_void;
    fn wl_resource_set_user_data(resource: *mut WlResource, data: *mut c_void);
    fn wl_resource_destroy(resource: *mut WlResource);
    fn wl_resource_get_id(resource: *mut WlResource) -> u32;
    fn wl_client_post_no_memory(client: *mut WlClient);
}

#[repr(C)]
struct CompositorImplementation {
    create_surface: unsafe extern "C" fn(*mut WlClient, *mut WlResource, u32),
    create_region: unsafe extern "C" fn(*mut WlClient, *mut WlResource, u32),
}
#[repr(C)]
struct SurfaceImplementation {
    destroy: unsafe extern "C" fn(*mut WlClient, *mut WlResource),
    attach: unsafe extern "C" fn(*mut WlClient, *mut WlResource, *mut WlResource, i32, i32),
    damage: unsafe extern "C" fn(*mut WlClient, *mut WlResource, i32, i32, i32, i32),
    frame: unsafe extern "C" fn(*mut WlClient, *mut WlResource, u32),
    set_opaque_region: unsafe extern "C" fn(*mut WlClient, *mut WlResource, *mut WlResource),
    set_input_region: unsafe extern "C" fn(*mut WlClient, *mut WlResource, *mut WlResource),
    commit: unsafe extern "C" fn(*mut WlClient, *mut WlResource),
}
#[repr(C)]
struct RegionImplementation {
    destroy: unsafe extern "C" fn(*mut WlClient, *mut WlResource),
    add: unsafe extern "C" fn(*mut WlClient, *mut WlResource, i32, i32, i32, i32),
    subtract: unsafe extern "C" fn(*mut WlClient, *mut WlResource, i32, i32, i32, i32),
}

// Este primer estado NO contiene píxeles; wl_shm se implementará después.
struct SurfaceState {
    commits: u64,
    callbacks: Vec<*mut WlResource>,
}

unsafe extern "C" fn surface_destroy_request(_: *mut WlClient, resource: *mut WlResource) {
    unsafe { wl_resource_destroy(resource) };
}
unsafe extern "C" fn surface_attach(_: *mut WlClient, _: *mut WlResource,
    buffer: *mut WlResource, _x: i32, _y: i32) {
    println!("wl_surface.attach: buffer {} (sin renderizado en etapa 09)",
        if buffer.is_null() { "NULL" } else { "presente" });
}
unsafe extern "C" fn surface_damage(_: *mut WlClient, _: *mut WlResource,
    _x: i32, _y: i32, _w: i32, _h: i32) {}

unsafe extern "C" fn callback_destroy(resource: *mut WlResource) {
    let ptr = unsafe { wl_resource_get_user_data(resource) }.cast::<SurfaceState>();
    if !ptr.is_null() {
        let state = unsafe { &mut *ptr };
        state.callbacks.retain(|&candidate| candidate != resource);
    }
}
unsafe extern "C" fn surface_frame(client: *mut WlClient, resource: *mut WlResource, id: u32) {
    let callback = unsafe { wl_resource_create(client, ptr::addr_of!(wl_callback_interface), 1, id) };
    if callback.is_null() {
        unsafe { wl_client_post_no_memory(client) };
        return;
    }
    let state_ptr = unsafe { wl_resource_get_user_data(resource) }.cast::<SurfaceState>();
    if state_ptr.is_null() {
        unsafe { wl_resource_destroy(callback) };
        return;
    }
    // Los callbacks se retienen hasta que tengamos un renderizador integrado.
    unsafe {
        wl_resource_set_implementation(callback, ptr::null(), state_ptr.cast(), Some(callback_destroy));
        (*state_ptr).callbacks.push(callback);
    }
}
unsafe extern "C" fn surface_set_region(_: *mut WlClient, _: *mut WlResource,
    _: *mut WlResource) {}
unsafe extern "C" fn surface_commit(_: *mut WlClient, resource: *mut WlResource) {
    let ptr = unsafe { wl_resource_get_user_data(resource) }.cast::<SurfaceState>();
    if !ptr.is_null() {
        let state = unsafe { &mut *ptr };
        state.commits += 1;
        println!("wl_surface #{}: commit {} (sin buffer)",
            unsafe { wl_resource_get_id(resource) }, state.commits);
    }
}
unsafe extern "C" fn surface_resource_destroy(resource: *mut WlResource) {
    let ptr = unsafe { wl_resource_get_user_data(resource) }.cast::<SurfaceState>();
    if !ptr.is_null() {
        let mut state = unsafe { Box::from_raw(ptr) };
        for callback in state.callbacks.drain(..) {
            unsafe {
                wl_resource_set_user_data(callback, ptr::null_mut());
                wl_resource_destroy(callback);
            }
        }
        println!("wl_surface #{} destruida", unsafe { wl_resource_get_id(resource) });
    }
}
unsafe extern "C" fn region_destroy_request(_: *mut WlClient, resource: *mut WlResource) {
    unsafe { wl_resource_destroy(resource) };
}
unsafe extern "C" fn region_add(_: *mut WlClient, _: *mut WlResource,
    _x: i32, _y: i32, _w: i32, _h: i32) {}
unsafe extern "C" fn region_subtract(_: *mut WlClient, _: *mut WlResource,
    _x: i32, _y: i32, _w: i32, _h: i32) {}

static COMPOSITOR_IMPL: CompositorImplementation = CompositorImplementation {
    create_surface: compositor_create_surface,
    create_region: compositor_create_region,
};
static SURFACE_IMPL: SurfaceImplementation = SurfaceImplementation {
    destroy: surface_destroy_request,
    attach: surface_attach,
    damage: surface_damage,
    frame: surface_frame,
    set_opaque_region: surface_set_region,
    set_input_region: surface_set_region,
    commit: surface_commit,
};
static REGION_IMPL: RegionImplementation = RegionImplementation {
    destroy: region_destroy_request,
    add: region_add,
    subtract: region_subtract,
};

unsafe extern "C" fn compositor_create_surface(
    client: *mut WlClient, _: *mut WlResource, id: u32,
) {
    let resource = unsafe { wl_resource_create(client, ptr::addr_of!(wl_surface_interface), 1, id) };
    if resource.is_null() {
        unsafe { wl_client_post_no_memory(client) };
        return;
    }
    let state = Box::into_raw(Box::new(SurfaceState { commits: 0, callbacks: Vec::new() }));
    unsafe { wl_resource_set_implementation(
        resource, (&raw const SURFACE_IMPL).cast(), state.cast(), Some(surface_resource_destroy)
    ) };
    println!("wl_surface #{} creada", id);
}
unsafe extern "C" fn compositor_create_region(
    client: *mut WlClient, _: *mut WlResource, id: u32,
) {
    let resource = unsafe { wl_resource_create(client, ptr::addr_of!(wl_region_interface), 1, id) };
    if resource.is_null() {
        unsafe { wl_client_post_no_memory(client) };
        return;
    }
    unsafe { wl_resource_set_implementation(
        resource, (&raw const REGION_IMPL).cast(), ptr::null_mut(), None
    ) };
    println!("wl_region #{} creada", id);
}
unsafe extern "C" fn compositor_bind(
    client: *mut WlClient, _: *mut c_void, _version: u32, id: u32,
) {
    let resource = unsafe { wl_resource_create(client, ptr::addr_of!(wl_compositor_interface), 1, id) };
    if resource.is_null() {
        unsafe { wl_client_post_no_memory(client) };
        return;
    }
    unsafe { wl_resource_set_implementation(
        resource, (&raw const COMPOSITOR_IMPL).cast(), ptr::null_mut(), None
    ) };
    println!("Cliente enlazó wl_compositor #{} versión 1", id);
}

struct Display(NonNull<WlDisplay>);
impl Drop for Display {
    fn drop(&mut self) {
        unsafe {
            wl_display_destroy_clients(self.0.as_ptr());
            wl_display_destroy(self.0.as_ptr());
        }
    }
}
unsafe extern "C" fn terminate_on_signal(signal: c_int, data: *mut c_void) -> c_int {
    println!("Señal {signal}: cerrando servidor");
    if !data.is_null() { unsafe { wl_display_terminate(data.cast()) }; }
    0
}
fn main() -> Result<(), Box<dyn Error>> {
    let raw = unsafe { wl_display_create() };
    let display = Display(NonNull::new(raw).ok_or("No se pudo crear wl_display")?);

    if std::env::var_os("XDG_RUNTIME_DIR").is_none() {
        return Err("Falta XDG_RUNTIME_DIR".into());
    }
    let global = unsafe { wl_global_create(
        display.0.as_ptr(), ptr::addr_of!(wl_compositor_interface), 1,
        ptr::null_mut(), Some(compositor_bind)
    ) };
    if global.is_null() { return Err("No se pudo registrar wl_compositor".into()); }

    let socket = unsafe { wl_display_add_socket_auto(display.0.as_ptr()) };
    if socket.is_null() {
        return Err(format!("No se pudo crear socket: {}", io::Error::last_os_error()).into());
    }
    let socket_name = unsafe { CStr::from_ptr(socket) }.to_string_lossy();

    let event_loop = unsafe { wl_display_get_event_loop(display.0.as_ptr()) };
    if event_loop.is_null() { return Err("No se pudo crear event loop".into()); }
    for signal in [2, 15] {
        let source = unsafe { wl_event_loop_add_signal(
            event_loop, signal, Some(terminate_on_signal), display.0.as_ptr().cast()
        ) };
        if source.is_null() { return Err(format!("No se pudo registrar señal {signal}").into()); }
    }

    println!("WAYLAND_DISPLAY={socket_name}");
    println!("wl_compositor v1 anunciado. Sin DRM/KMS, wl_shm ni ventanas aún.");
    println!("Ctrl+C para salir.");
    unsafe { wl_display_run(display.0.as_ptr()) };
    Ok(())
}
