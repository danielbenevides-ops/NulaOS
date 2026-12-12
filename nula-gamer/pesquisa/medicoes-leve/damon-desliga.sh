#!/bin/bash
echo off > /sys/kernel/mm/damon/admin/kdamonds/0/state 2>/dev/null; true
