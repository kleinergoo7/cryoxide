#pragma once
// Rename WinMain so a Linux main() driver can call it (see dedicated_driver.cpp).
#define WinMain CryDedicatedWinMain
