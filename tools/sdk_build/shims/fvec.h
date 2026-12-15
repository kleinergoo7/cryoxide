#pragma once
// Shim for the missing SSE fvec.h (RenderDll StdAfx includes it
// before platform.h; pull platform basics in first so f32/f64 and
// Vec3 types are defined).
#include <platform.h>
#include "Cry_Math.h"
#include "Cry_Vector3.h"
