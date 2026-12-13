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

        /// NovaOS has no winit display server: no monitors are listed.
        pub fn available_monitors(&self) -> std::vec::IntoIter<MonitorHandle> {
            Vec::new().into_iter()
        }

        pub fn current_monitor(&self) -> Option<MonitorHandle> {
            None
        }

        pub fn primary_monitor(&self) -> Option<MonitorHandle> {
            None
        }
    }

    /// Opaque monitor token. Never enumerated on NovaOS.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub struct MonitorHandle(isize);

    impl MonitorHandle {
        pub fn scale_factor(&self) -> f64 {
            1.0
        }

        pub fn position(&self) -> super::dpi::PhysicalPosition<i32> {
            super::dpi::PhysicalPosition::new(0, 0)
        }

        pub fn size(&self) -> super::dpi::PhysicalSize<u32> {
            super::dpi::PhysicalSize::new(0, 0)
        }

        pub fn name(&self) -> Option<String> {
            None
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

    #[derive(Debug)]
    pub enum HandleError {
        NotSupported,
        Unavailable,
    }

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
    /// Stub builder.  Upstream helpers are generic over the event type `T`
    /// (`EventLoopBuilder<T>`), so keep the parameter even though NovaOS never
    /// runs a winit event loop.
    pub struct EventLoopBuilder<T = ()> {
        _private: core::marker::PhantomData<T>,
    }

    impl<T> Default for EventLoopBuilder<T> {
        fn default() -> Self {
            Self { _private: core::marker::PhantomData }
        }
    }
}

pub mod dpi {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct PhysicalPosition<P> {
        pub x: P,
        pub y: P,
    }

    impl<P> PhysicalPosition<P> {
        pub fn new(x: P, y: P) -> Self {
            Self { x, y }
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct PhysicalSize<P> {
        pub width: P,
        pub height: P,
    }

    impl<P> PhysicalSize<P> {
        pub fn new(width: P, height: P) -> Self {
            Self { width, height }
        }
    }
}

pub mod platform {
    pub mod x11 {
        pub trait EventLoopBuilderExtX11 {
            fn with_x11(&mut self) -> &mut Self;
        }

        impl<T> EventLoopBuilderExtX11 for crate::event_loop::EventLoopBuilder<T> {
            fn with_x11(&mut self) -> &mut Self {
                self
            }
        }
    }

    pub mod windows {
        /// Windows-only extension trait used by craft-ui-shell to read a
        /// monitor's native HMONITOR. NovaOS has no monitors, so the stub
        /// handle returns a dummy value and is never actually enumerated.
        pub trait MonitorHandleExtWindows {
            fn hmonitor(&self) -> isize;
        }

        impl MonitorHandleExtWindows for crate::window::MonitorHandle {
            fn hmonitor(&self) -> isize {
                0
            }
        }
    }
}
