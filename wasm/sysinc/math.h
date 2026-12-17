/* SPDX-License-Identifier: MPL-2.0 */
#pragma once
float sinf(float x);
float cosf(float x);
float tanf(float x);
float expf(float x);
float exp2f(float x);
float log10f(float x);
float log2f(float x);
float powf(float x, float y);
float sqrtf(float x);
float fabsf(float x);
float floorf(float x);
float roundf(float x);
long lroundf(float x);
float fmaxf(float x, float y);
float fminf(float x, float y);

double sin(double x);
double cos(double x);
double exp(double x);
double pow(double x, double y);
double sqrt(double x);
double fabs(double x);
double floor(double x);
double fmod(double x, double y);

#define isfinite(x) (((x) - (x)) == 0.0)
