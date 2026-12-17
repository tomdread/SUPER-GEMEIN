/* SPDX-License-Identifier: MPL-2.0 */
#pragma once
#include <stddef.h>
void *calloc(size_t nmemb, size_t size);
void free(void *ptr);
int atoi(const char *nptr);
void qsort(void *base, size_t nmemb, size_t size, int (*compar)(const void *, const void *));
