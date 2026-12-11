//! GL timestamp queries of one context, for the GPU times of a frame
//! (`docs/spec/gpu-frame.md`, section 4). A timestamp holds no query open
//! and binds nothing, so it changes no state that a core sees, and a core
//! that times its own work with a time-elapsed query keeps its one active
//! query.
//!
//! The functions come from `eglGetProcAddress` by the names of the
//! extension the context lists, not through glow: glow panics on a call of
//! a function it did not load, and Mesa gives an address for any name.

use std::cell::Cell;

use super::{EglInstance, Gl};
use crate::gles::GlesError;
use crate::gles::gpu_time::{Disjoint, GPU_TIME_RING, GpuTimes, Stamps};

/// `GL_TIMESTAMP` of GL 3.3 and `GL_TIMESTAMP_EXT`.
const TIMESTAMP: u32 = 0x8E28;
/// `GL_QUERY_RESULT`.
const QUERY_RESULT: u32 = 0x8866;
/// `GL_QUERY_RESULT_AVAILABLE`.
const QUERY_RESULT_AVAILABLE: u32 = 0x8867;
/// `GL_GPU_DISJOINT_EXT`: the GPU clock jumped since the last read, so the
/// timestamps read since then may be wrong.
const GPU_DISJOINT: u32 = 0x8FBB;
/// `GL_QUERY_COUNTER_BITS`: the bits of the timestamp counter; 0 means
/// the GL has no timestamps although it lists the extension.
const QUERY_COUNTER_BITS: u32 = 0x8864;
/// `GL_QUERY_BUFFER_BINDING`: the buffer that a read of a query result
/// writes into, from desktop GL 4.4 or `GL_ARB_query_buffer_object`.
const QUERY_BUFFER_BINDING: u32 = 0x9193;
/// `GL_NO_ERROR`.
const GL_NO_ERROR: u32 = 0;

type GenQueries = unsafe extern "system" fn(i32, *mut u32);
type GetQueryiv = unsafe extern "system" fn(u32, u32, *mut i32);
type QueryCounter = unsafe extern "system" fn(u32, u32);
type QueryObjectU32 = unsafe extern "system" fn(u32, u32, *mut u32);
type QueryObjectU64 = unsafe extern "system" fn(u32, u32, *mut u64);

/// Which timestamp of a slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::gles) enum Mark {
    /// Before the first command of the work.
    Start,
    /// After the last command of the work.
    End,
}

/// The timestamp queries of one context: a start and an end query for
/// each slot of the ring.
///
/// The query names and the function addresses belong to the context that
/// was current at [`of_current`](Self::of_current). Every call needs that
/// context current, and the queries go with it: the owner drops them with
/// the context and never uses them in another one.
pub(in crate::gles) struct StampQueries {
    counter: QueryCounter,
    object_u32: QueryObjectU32,
    object_u64: QueryObjectU64,
    queries: [[u32; 2]; GPU_TIME_RING],
    /// OpenGL ES, whose extension reports a jump of the GPU clock.
    es: bool,
    /// The context can have a query buffer bound (desktop GL 4.4 or
    /// `GL_ARB_query_buffer_object`).
    query_buffer: bool,
    disjoint: Cell<Disjoint>,
}

impl StampQueries {
    /// The queries of the current context, whose GL is `gl`, or `None`
    /// when it has no timestamps: OpenGL ES with no
    /// `GL_EXT_disjoint_timer_query`, desktop GL with no
    /// `GL_ARB_timer_query`, a timestamp counter of 0 bits, or a failed
    /// setup.
    ///
    /// # Errors
    ///
    /// [`GlesError::Gl`] when a GL error is pending before the setup: the
    /// setup reads the error state, so it would hide an error of the
    /// caller.
    pub(in crate::gles) fn of_current(
        lib: &EglInstance,
        gl: &glow::Context,
        es: bool,
    ) -> Result<Option<Self>, GlesError> {
        use glow::HasContext as _;
        // SAFETY: the context is current, as the caller says.
        let code = unsafe { gl.get_error() };
        if code != GL_NO_ERROR {
            return Err(GlesError::Gl {
                call: "a step before the timestamp queries",
                code,
            });
        }
        let (extension, names) = if es {
            (
                "GL_EXT_disjoint_timer_query",
                [
                    "glGenQueriesEXT",
                    "glQueryCounterEXT",
                    "glGetQueryObjectuivEXT",
                    "glGetQueryObjectui64vEXT",
                    "glGetQueryivEXT",
                ],
            )
        } else {
            (
                "GL_ARB_timer_query",
                [
                    "glGenQueries",
                    "glQueryCounter",
                    "glGetQueryObjectuiv",
                    "glGetQueryObjectui64v",
                    "glGetQueryiv",
                ],
            )
        };
        if !gl.supported_extensions().contains(extension) {
            return Ok(None);
        }
        let [generate, counter, object_u32, object_u64, query_iv] =
            names.map(|n| lib.get_proc_address(n));
        let (Some(generate), Some(counter), Some(object_u32), Some(object_u64), Some(query_iv)) =
            (generate, counter, object_u32, object_u64, query_iv)
        else {
            return Ok(None);
        };
        // SAFETY: each address came from eglGetProcAddress by the name of
        // a function of the extension the context lists, with the
        // signature that the extension gives it: glGenQueries(GLsizei,
        // GLuint *), glQueryCounter(GLuint, GLenum),
        // glGetQueryObjectuiv(GLuint, GLenum, GLuint *),
        // glGetQueryObjectui64v(GLuint, GLenum, GLuint64 *) and
        // glGetQueryiv(GLenum, GLenum, GLint *).
        let (generate, counter, object_u32, object_u64, query_iv) = unsafe {
            (
                std::mem::transmute::<extern "system" fn(), GenQueries>(generate),
                std::mem::transmute::<extern "system" fn(), QueryCounter>(counter),
                std::mem::transmute::<extern "system" fn(), QueryObjectU32>(object_u32),
                std::mem::transmute::<extern "system" fn(), QueryObjectU64>(object_u64),
                std::mem::transmute::<extern "system" fn(), GetQueryiv>(query_iv),
            )
        };
        let mut bits = 0i32;
        // SAFETY: the context is current; GL_TIMESTAMP with
        // GL_QUERY_COUNTER_BITS is a valid pair of the extension, and
        // `bits` is a GLint for the function to write.
        let code = unsafe {
            query_iv(TIMESTAMP, QUERY_COUNTER_BITS, &mut bits);
            gl.get_error()
        };
        if code != GL_NO_ERROR || bits <= 0 {
            return Ok(None);
        }
        let mut names = [0u32; 2 * GPU_TIME_RING];
        let Ok(count) = i32::try_from(names.len()) else {
            return Ok(None);
        };
        // SAFETY: the context is current, as the caller says, and `names`
        // holds `count` values for glGenQueries to write.
        let code = unsafe {
            generate(count, names.as_mut_ptr());
            gl.get_error()
        };
        if code != GL_NO_ERROR || names.contains(&0) {
            return Ok(None);
        }
        let version = gl.version();
        let query_buffer = !es
            && ((version.major, version.minor) >= (4, 4)
                || gl
                    .supported_extensions()
                    .contains("GL_ARB_query_buffer_object"));
        let mut queries = [[0u32; 2]; GPU_TIME_RING];
        for (pair, chunk) in queries.iter_mut().zip(names.chunks_exact(2)) {
            *pair = [chunk[0], chunk[1]];
        }
        Ok(Some(Self {
            counter,
            object_u32,
            object_u64,
            queries,
            es,
            query_buffer,
            disjoint: Cell::new(Disjoint::default()),
        }))
    }

    /// Writes the timestamp `mark` of `slot` when the GPU gets to it. The
    /// context of these queries is current.
    pub(in crate::gles) fn mark(&self, slot: usize, mark: Mark) {
        let Some(pair) = self.queries.get(slot) else {
            return;
        };
        let query = match mark {
            Mark::Start => pair[0],
            Mark::End => pair[1],
        };
        // SAFETY: the context of the queries is current, as the caller
        // says; the query is one of its own names.
        unsafe { (self.counter)(query, TIMESTAMP) };
    }

    /// Reads every core slot of `times` whose result is there, with no
    /// wait. The context of these queries is current.
    pub(in crate::gles) fn read_core(&self, gl: &glow::Context, times: &mut GpuTimes) {
        for (slot, stamps) in self
            .ready(gl, slots(times.core_waiting()))
            .into_iter()
            .flatten()
        {
            times.core_read(slot, stamps);
        }
        times.settle();
    }

    /// Reads every composite slot of `times` whose result is there, with
    /// no wait. `gl` is the current context of these queries.
    pub(in crate::gles) fn read_compose(&self, gl: &Gl<'_>, times: &mut GpuTimes) {
        for (slot, stamps) in self
            .ready(gl.gl, slots(times.compose_waiting()))
            .into_iter()
            .flatten()
        {
            times.compose_read(slot, stamps);
        }
        times.settle();
    }

    /// The results of the `waiting` slots that are there, each `None`
    /// when a jump of the GPU clock spoils it. It reads nothing while a
    /// query buffer is bound: a core can leave one bound, and a read of a
    /// result would then write into the core's buffer, not into our
    /// value. The results then wait for a later frame; when their slot
    /// comes round, their frames go with the composite time only. The jump
    /// is read only when a result is there, so a frame with nothing to
    /// read leaves the flag to the core.
    fn ready(
        &self,
        gl: &glow::Context,
        waiting: [Option<usize>; GPU_TIME_RING],
    ) -> [Option<(usize, Option<Stamps>)>; GPU_TIME_RING] {
        let mut out = [None; GPU_TIME_RING];
        if self.query_buffer_bound(gl) {
            return out;
        }
        let mut any = false;
        for (place, slot) in out.iter_mut().zip(waiting.into_iter().flatten()) {
            *place = self.result(slot).map(|stamps| (slot, Some(stamps)));
            any |= place.is_some();
        }
        if !any {
            return out;
        }
        let mut disjoint = self.disjoint.get();
        let drop = disjoint.drops(self.disjoint(gl));
        self.disjoint.set(disjoint);
        if drop {
            for (_, stamps) in out.iter_mut().flatten() {
                *stamps = None;
            }
        }
        out
    }

    /// True when the context has a query buffer bound.
    fn query_buffer_bound(&self, gl: &glow::Context) -> bool {
        use glow::HasContext as _;
        // SAFETY: the context is current, and GL_QUERY_BUFFER_BINDING is
        // a state of the version or the extension that `new` found in it.
        self.query_buffer && unsafe { gl.get_parameter_i32(QUERY_BUFFER_BINDING) } != 0
    }

    /// The two timestamps of `slot`, or `None` while either is not there.
    /// A read of a result that is not there would wait for the GPU, so
    /// both are checked first.
    fn result(&self, slot: usize) -> Option<Stamps> {
        let [start, end] = *self.queries.get(slot)?;
        let ready = |query| {
            let mut available = 0u32;
            // SAFETY: the context of the queries is current; the query is
            // its own and was written (the slot waits for it), and
            // `available` is a GLuint for the function to write.
            unsafe { (self.object_u32)(query, QUERY_RESULT_AVAILABLE, &mut available) };
            available != 0
        };
        if !ready(start) || !ready(end) {
            return None;
        }
        let value = |query| {
            let mut ns = 0u64;
            // SAFETY: as above, and the result is available, so the read
            // does not wait; `ns` is a GLuint64 for the function to write.
            unsafe { (self.object_u64)(query, QUERY_RESULT, &mut ns) };
            ns
        };
        Some(Stamps {
            start: value(start),
            end: value(end),
        })
    }

    /// True when the GPU clock jumped since the last read. The read clears
    /// the flag of the context, which in the core context is the core's
    /// flag too. Desktop GL has no such report.
    fn disjoint(&self, gl: &glow::Context) -> bool {
        use glow::HasContext as _;
        // SAFETY: the context is current, and GL_GPU_DISJOINT_EXT is a
        // state of the extension that `new` found in it.
        self.es && unsafe { gl.get_parameter_i32(GPU_DISJOINT) } != 0
    }
}

/// The slots of `waiting` in a fixed array, so the caller can change the
/// times while it walks them.
fn slots(waiting: impl Iterator<Item = usize>) -> [Option<usize>; GPU_TIME_RING] {
    let mut out = [None; GPU_TIME_RING];
    for (place, slot) in out.iter_mut().zip(waiting) {
        *place = Some(slot);
    }
    out
}
