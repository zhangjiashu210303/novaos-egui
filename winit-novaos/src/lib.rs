//! winit stub for NovaOS.
//!
//! The upstream Craft apps reference winit types at the type level (dialog
//! bookkeeping keeps `Weak<winit::window::Window>`, the X11 helpers test raw
//! handle kinds).  On NovaOS the kernel shim owns windows, so this crate only
//! provides the type surface nothing real ever instantiates.

pub mod window {
    /// Opaque window token.  Never constructed on NovaOS: the kernel shim
    /// owns windows and [`eframe-novaos`](crates eframe) returns `None` from
    /// `Frame::winit_window`.
    #[derive(Debug)]
    pub struct Window {
        _private: (),
    }

    impl Window {
        /// Stable dummy id, mirrors winit's `WindowId::dummy`.
        pub fn id(&self) -> WindowId {
            WindowId::dummy()
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub struct WindowId(u64);

    impl WindowId {
        pub fn dummy() -> Self {
            WindowId(0)
        }
        pub fn into_raw(self) -> u64 {
            self.0
        }
    }
}

pub mod raw_window_handle {
    //! Minimal mirror of the `raw-window-handle` surface the apps touch.
    use core::ffi::c_ulong;
    use core::ffi::c_void;

    #[derive(Debug, Clone, Copy)]
    pub struct XlibHandle {
        pub window: c_ulong,
        pub display: *mut c_void,
    }

    #[derive(Debug, Clone, Copy)]
    pub struct XcbHandle {
        pub window: u32,
        pub connection: *mut c_void,
    }

    #[derive(Debug)]
    pub enum RawWindowHandle {
        Xlib(XlibHandle),
        Xcb(XcbHandle),
        Other,
    }

    #[derive(Debug)]
    pub enum RawDisplayHandle {
        Xlib(XlibDisplayHandle),
        Xcb(XcbDisplayHandle),
        Other,
    }

    #[derive(Debug, Clone, Copy)]
    pub struct XlibDisplayHandle {
        pub display: *mut c_void,
    }

    #[derive(Debug, Clone, Copy)]
    pub struct XcbDisplayHandle {
        pub connection: *mut c_void,
    }

    pub struct HandleError;

    pub struct WindowHandle<'a> {
        _marker: core::marker::PhantomData<&'a ()>,
    }

    impl<'a> WindowHandle<'a> {
        pub fn as_raw(&self) -> RawWindowHandle {
            RawWindowHandle::Other
        }
    }

    pub struct DisplayHandle<'a> {
        _marker: core::marker::PhantomData<&'a ()>,
    }

    impl<'a> DisplayHandle<'a> {
        pub fn as_raw(&self) -> RawDisplayHandle {
            RawDisplayHandle::Other
        }
    }

    pub trait HasWindowHandle {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError>;
    }

    pub trait HasDisplayHandle {
        fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError>;
    }
}

pub mod event_loop {
    /// Stub builder; the apps only name it behind `#[cfg(unix)]` gates.
    pub struct EventLoopBuilder {
        _private: (),
    }
}

pub mod platform {
    pub mod x11 {
        pub trait EventLoopBuilderExtX11 {
            fn with_x11(&mut self) -> &mut Self;
        }

        impl EventLoopBuilderExtX11 for crate::event_loop::EventLoopBuilder {
            fn with_x11(&mut self) -> &mut Self {
                self
            }
        }
    }
}
