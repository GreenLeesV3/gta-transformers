#pragma once
#include <Windows.h>
#include <cstdint>

void tf_fault_path(const wchar_t* path);
std::uint64_t tf_native_begin(std::uint64_t hash, const std::uint64_t* args, unsigned count);
void tf_native_end(std::uint64_t sequence);
void tf_native_wait(bool waiting);
LONG tf_fault_filter(EXCEPTION_POINTERS* exception);
